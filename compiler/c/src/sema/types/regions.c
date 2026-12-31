#include "regions.h"
#include "associated_regions.h"
#include "base/arena.h"
#include "instance.h"
#include "sema/check/choose.h"
#include "sema/check/reflection.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/traits.h"
#include "syntax/node.h"
#include "type.h"
#include <stdlib.h>

// The references a record declaration writes share one lifetime. Its type arguments
// retain theirs, even when two arguments are instantiated with the same type.
bool own_region(Type type) {
    const Record *r = record_if_any(type);
    return r && r->item && r->item->value.record->holds_ref;
}

static Generics arguments_of(Type type) {
    if (record_if_any(type)) {
        return named_record(type)->generics;
    }
    if (type.kind == DYN_TYPE) {
        return trait_arguments(object_bound(type));
    }
    return (Generics){0};
}

size_t region_count(Type type) {
    size_t count = 0;
    while (element_if_any(type)) {
        if (reference(type)) {
            ++count;
        }
        type = *element_of(type);
    }
    if (type.kind == FUNCTION_TYPE) {
        count += 1 + signature_of(type)->given_count;
    } else if (type.kind == TUPLE_TYPE || is_closure(type)) {
        for (size_t i = 0; i < named_record(type)->count; i++) {
            count += region_count(named_record(type)->members[i].type);
        }
    } else if (record_if_any(type) || type.kind == DYN_TYPE) {
        count += type.kind == DYN_TYPE || own_region(type) ? 1U : 0U;
        const Generics g = arguments_of(type);
        for (size_t i = 0; i < g.count; i++) {
            count += region_count(g.args[i].type);
        }
    }
    return count;
}

bool in_doubt(Type type) {
    while (element_if_any(type)) {
        type = *element_of(type);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            if (in_doubt(named_record(type)->members[i].type)) {
                return true;
            }
        }
        return false;
    }
    const Record *r = record_if_any(type);
    if (!r || !r->item) {
        return type.kind == UNKNOWN;
    }
    bool found = r->item->value.record->in_doubt;
    for (size_t i = 0; i < r->generics.count; ++i) {
        found = found || (r->generics.params[i]->node->kind == N_TYPE_PARAM &&
                          in_doubt(r->generics.args[i].type));
    }
    return found;
}
bool surely_refers(Type type) {
    while (element_if_any(type)) {
        if (reference(type)) {
            return true;
        }
        type = *element_of(type);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            if (surely_refers(named_record(type)->members[i].type)) {
                return true;
            }
        }
        return false;
    }
    const Record *r = record_if_any(type);
    if (!r || !r->item) {
        return type.kind == FUNCTION_TYPE || type.kind == DYN_TYPE;
    }
    bool found = own_region(type) && !r->item->value.record->in_doubt;
    for (size_t i = 0; i < r->generics.count; ++i) {
        found = found || surely_refers(r->generics.args[i].type);
    }
    return found;
}

bool holds_reference(Type type) {
    return region_count(type) != 0;
}

SourceRegion declared_region(Type pattern, Type type, size_t position) {
    while (element_if_any(pattern) && element_if_any(type)) {
        if (reference(type)) {
            if (!position) {
                return (SourceRegion){0};
            }
            --position;
        }
        pattern = *element_of(pattern);
        type = *element_of(type);
    }
    if (pattern.kind == INFER_TYPE) {
        return (SourceRegion){.position = SIZE_MAX};
    }
    if (pattern.kind == TYPE_PARAM) {
        return (SourceRegion){
            .parameter = parameter_if_any(pattern), .position = position, .associated = type};
    }
    if (pattern.kind != type.kind) {
        return (SourceRegion){0};
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count && i < named_record(pattern)->count; i++) {
            const Type item = named_record(type)->members[i].type;
            const size_t count = region_count(item);
            if (position < count) {
                return declared_region(named_record(pattern)->members[i].type, item, position);
            }
            position -= count;
        }
    } else if (type.kind == FUNCTION_TYPE) {
        if (!position) {
            return (SourceRegion){0};
        }
        const Function *a = signature_of(pattern), *b = signature_of(type);
        if (position > b->given_count) {
            return (SourceRegion){.position = SIZE_MAX};
        }
        position = b->given[position - 1];
        for (size_t i = 0; i <= a->arity && i <= b->arity; i++) {
            const Type item = i ? b->params[i - 1].type : b->result;
            const size_t count = region_count(item);
            if (position < count) {
                Type from = i ? a->params[i - 1].type : a->result;
                return declared_region(from, item, position);
            }
            position -= count;
        }
    } else if (record_if_any(type) || type.kind == DYN_TYPE) {
        if (type.kind == DYN_TYPE || own_region(type)) {
            if (!position) {
                return (SourceRegion){0};
            }
            --position;
        }
        const Generics a = arguments_of(pattern), b = arguments_of(type);
        for (size_t i = 0; i < a.count && i < b.count; i++) {
            const size_t count = region_count(b.args[i].type);
            if (position < count) {
                return declared_region(a.args[i].type, b.args[i].type, position);
            }
            position -= count;
        }
    }
    return (SourceRegion){0};
}

bool given_region(const Function *f, size_t position) {
    size_t lo = 0, hi = f->given_count;
    while (lo < hi) {
        const size_t mid = lo + (hi - lo) / 2;
        if (f->given[mid] < position) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    return lo < f->given_count && f->given[lo] == position;
}

void signature_regions(Arena *arena, const Function *declared, Function *actual) {
    size_t total = region_count(actual->result);
    for (size_t i = 0; i < actual->arity; ++i) {
        total += region_count(actual->params[i].type);
    }
    size_t *given = NULL;
    size_t written = 0, position = 0, count = 0;
    for (size_t i = 0; i <= actual->arity && i <= declared->arity; ++i) {
        const Type pattern = i ? declared->params[i - 1].type : declared->result;
        const Type type = i ? actual->params[i - 1].type : actual->result;
        const size_t regions = region_count(type);
        for (size_t j = 0; j < regions; ++j, ++position) {
            const SourceRegion source = declared_region(pattern, type, j);
            if (!source.parameter && source.position != SIZE_MAX &&
                !given_region(declared, written++)) {
                continue;
            }
            if (!given) {
                given = NEW(arena, size_t, total);
            }
            given[count++] = position;
        }
    }
    actual->given = given;
    actual->given_count = count;
}

static size_t in_owner(Type owner, SourceRegion found) {
    if (!found.parameter) {
        return found.position;
    }
    const Record *r = named_record(owner);
    size_t offset = own_region(owner) ? 1U : 0U;
    for (size_t j = 0; j < r->generics.count; j++) {
        if (r->generics.params[j] == found.parameter) {
            return offset + found.position;
        }
        offset += region_count(r->generics.args[j].type);
    }
    return 0;
}
SourceRegion field_regions(Arena *arena, Type owner, const Member *field, size_t position) {
    const Record *r = record_of(owner);
    if (owner.kind == TUPLE_TYPE || r->closure) {
        for (size_t j = 0; j < field->index; j++) {
            position += region_count(r->members[j].type);
        }
        return (SourceRegion){.position = position};
    }
    if (r->derived) {
        const DerivedFields *fields = r->derived;
        if (!fields->offsets ||
            position >= fields->offsets[field->index + 1] - fields->offsets[field->index]) {
            return (SourceRegion){.position = SIZE_MAX};
        }
        return (SourceRegion){.position =
                                  fields->positions[fields->offsets[field->index] + position]};
    }
    const Record *master = r->item->value.record;
    if (field->index >= master->count) {
        return (SourceRegion){0};
    }
    const Type pattern = master->members[field->index].type;
    SourceRegion found =
        mapped_region(arena, declared_region(pattern, field->type, position), r->generics);
    for (SourceRegion *p = &found; p; p = p->next) {
        p->position = in_owner(owner, *p);
        p->parameter = NULL;
    }
    return found;
}
static size_t through_turns(Arena *arena, Type owner, SourceRegion from, const Turn *turn) {
    while (from.parameter && from.parameter->reflected) {
        const ReflectedParameter *part = from.parameter->reflected;
        while (turn && turn->loop != part->loop) {
            turn = turn->outer;
        }
        if (!turn || turn->value.kind != REFLECT_FIELD) {
            return SIZE_MAX;
        }
        from.position =
            field_regions(arena, turn->value.owner, turn->value.part.field, from.position).position;
        if (from.position == SIZE_MAX) {
            return SIZE_MAX;
        }
        from.parameter = part->owner;
        turn = turn->outer;
    }
    return in_owner(owner, from);
}

void derived_regions(Arena *arena, Type owner, Record *record, Expansion fields) {
    size_t *offsets = NEW(arena, size_t, record->count + 1);
    offsets[0] = 0;
    for (size_t i = 0; i < record->count; ++i) {
        offsets[i + 1] = offsets[i] + region_count(record->members[i].type);
    }
    if (!offsets[record->count]) {
        return;
    }
    size_t *positions = NEW(arena, size_t, offsets[record->count]);
    DerivedFields *of = NEW(arena, DerivedFields, 1);
    *of = *record->derived;
    of->offsets = offsets;
    of->positions = positions;
    record->derived = of;
    for (size_t i = 0; i < record->count; ++i) {
        const Member *m = &record->members[i];
        while (fields.node && fields.node != m->declaration) {
            advance(&fields);
        }
        if (offsets[i] != offsets[i + 1]) {
            Type pattern = {0};
            for (size_t j = 0; j < of->count; ++j) {
                if (of->members[j].declaration == m->declaration) {
                    pattern = of->members[j].type;
                    break;
                }
            }
            for (size_t j = offsets[i]; j < offsets[i + 1]; ++j) {
                const SourceRegion found = mapped_region(
                    arena, declared_region(pattern, m->type, j - offsets[i]), record->generics);
                positions[j] = through_turns(arena, owner, found, fields.turn);
            }
        }
        if (fields.node) {
            advance(&fields);
        }
    }
}
static void info_at(Type type, size_t first, size_t position, RegionInfo *info) {
    while (element_if_any(type)) {
        if (reference(type)) {
            if (position == first) {
                info->of = type;
                return;
            }
            info->outer = first++;
        }
        // Nothing replaces the value behind a `&mut dyn` or a `*mut fn`, whose size is not known,
        // so what it holds may be taken to live shorter.
        if ((type.kind == MUT_REF || type.kind == MUT_PTR) && element_of(type)->kind != DYN_TYPE &&
            element_of(type)->kind != FUNCTION_TYPE) {
            info->invariant = true;
        }
        type = *element_of(type);
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = signature_of(type);
        info->of = type;
        if (position == first) {
            info->hides = true;
        } else {
            const size_t given = f->given[position - first - 1];
            if (given >= region_count(f->result)) {
                info->invariant = true;
            } else {
                const RegionInfo part = region_info(f->result, given);
                info->invariant = info->invariant || part.invariant;
                info->hides = part.hides;
                info->of = part.of;
            }
        }
        return;
    }
    if (type.kind == TUPLE_TYPE || is_closure(type)) {
        for (size_t j = 0; j < named_record(type)->count; ++j) {
            const Type item = named_record(type)->members[j].type;
            const size_t end = first + region_count(item);
            if (position < end) {
                info_at(item, first, position, info);
                return;
            }
            first = end;
        }
    } else if (record_if_any(type) || type.kind == DYN_TYPE) {
        const size_t own = first;
        const bool dynamic = type.kind == DYN_TYPE;
        const bool has_region = dynamic || own_region(type);
        if (has_region && position == first) {
            info->of = type;
            if (dynamic) {
                info->hides = true;
            } else {
                const Record *r = named_record(type)->item->value.record;
                info->invariant = info->invariant || r->invariant;
                info->hides = r->hides;
            }
            return;
        }
        if (has_region) {
            ++first;
        }
        const Generics args = arguments_of(type);
        for (size_t i = 0; i < args.count; ++i) {
            const Type item = args.args[i].type;
            const size_t end = first + region_count(item);
            if (position < end) {
                const Parameter *p = args.params[i];
                if (has_region && !dynamic && p->lent) {
                    info->outer = own;
                }
                info->invariant = info->invariant || dynamic || p->invariant;
                info_at(item, first, position, info);
                return;
            }
            first = end;
        }
    }
    abort();
}
RegionInfo region_info(Type type, size_t position) {
    RegionInfo info = {.outer = SIZE_MAX};
    info_at(type, 0, position, &info);
    return info;
}
