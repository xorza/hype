#include "regions.h"
#include "associated_regions.h"
#include "base/arena.h"
#include "instance.h"
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include "type.h"
#include <assert.h>

// The references that a struct or an enum writes share one. Its type arguments keep theirs, even
// where two of them are one type.
static bool own_region(Type type) {
    if (reference(type) || type.kind == DYN_TYPE || type.kind == FUNCTION_TYPE) {
        return true;
    }
    const Record *r = record_if_any(type);
    return r && r->item && r->item->value.record->holds_ref;
}

size_t region_count(Type type) {
    size_t count = 0;
    while (element_if_any(type)) {
        count += reference(type) ? 1U : 0U;
        type = *element_of(type);
    }
    if (type.kind == FUNCTION_TYPE) {
        return count + 1 + signature_of(type)->given_count;
    }
    if (type.kind == EXTERN_FUNCTION) {
        // What it takes and gives lends nothing.
        return count;
    }
    return count + part_start(type, part_count(type));
}
size_t part_start(Type type, size_t nth) {
    assert(type.kind != FUNCTION_TYPE);
    size_t start = own_region(type) ? 1U : 0U;
    for (size_t i = 0; i < nth; ++i) {
        start += region_count(type_part(type, i));
    }
    return start;
}
size_t given_start(Type type) {
    return (type.kind == FUNCTION_TYPE ? 0 : part_start(type, 0)) + 1;
}
RegionPart region_part(Type type, size_t position) {
    assert(type.kind != FUNCTION_TYPE);
    if (own_region(type)) {
        if (!position) {
            return (RegionPart){.nth = SIZE_MAX};
        }
        --position;
    }
    size_t nth = 0;
    for (size_t count = region_count(type_part(type, 0)); position >= count;
         count = region_count(type_part(type, nth))) {
        position -= count;
        ++nth;
    }
    return (RegionPart){.nth = nth, .position = position};
}
size_t signature_start(const Function *f, size_t nth) {
    size_t start = 0;
    for (size_t i = 0; i < nth; ++i) {
        start += region_count(i ? f->params[i - 1].type : f->result);
    }
    return start;
}
RegionPart signature_part(const Function *f, size_t position) {
    size_t nth = 0;
    for (size_t count = region_count(f->result); position >= count;
         count = region_count(f->params[nth - 1].type)) {
        position -= count;
        ++nth;
        assert(nth <= f->arity);
    }
    return (RegionPart){.nth = nth, .position = position};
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
    while (pattern.kind != INFER_TYPE && pattern.kind != TYPE_PARAM) {
        if (pattern.kind != type.kind && !(element_if_any(pattern) && element_if_any(type))) {
            return (SourceRegion){0};
        }
        RegionPart in = {.nth = SIZE_MAX};
        if (type.kind != FUNCTION_TYPE) {
            in = region_part(type, position);
        } else if (position) {
            const Function *f = signature_of(type);
            if (position > f->given_count) {
                return (SourceRegion){.position = SIZE_MAX};
            }
            in = signature_part(f, f->given[position - 1]);
        }
        if (in.nth >= part_count(pattern)) {
            return (SourceRegion){0};
        }
        pattern = type_part(pattern, in.nth);
        type = type_part(type, in.nth);
        position = in.position;
    }
    if (pattern.kind == INFER_TYPE) {
        return (SourceRegion){.position = SIZE_MAX};
    }
    return (SourceRegion){
        .parameter = parameter_if_any(pattern), .position = position, .associated = type};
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
    const Generics own = named_record(owner)->generics;
    for (size_t i = 0; i < own.count; ++i) {
        if (own.params[i] == found.parameter) {
            return part_start(owner, i) + found.position;
        }
    }
    return 0;
}
SourceRegion field_regions(Arena *arena, Type owner, const Member *field, size_t position) {
    const Record *r = record_of(owner);
    if (owner.kind == TUPLE_TYPE || r->closure) {
        return (SourceRegion){.position = part_start(owner, field->index) + position};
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
// Whether a value of the type may be one of the parameter's, or have one: what a `fn` gives is of
// no value, and an associated type may refer to nothing of its owner's.
static bool stands_in(Type type, const Parameter *p) {
    if (type.kind == FUNCTION_TYPE) {
        return false;
    }
    if (parameter_if_any(type)) {
        return parameter_if_any(type) == p;
    }
    for (size_t i = 0; i < part_count(type); ++i) {
        if (stands_in(type_part(type, i), p)) {
            return true;
        }
    }
    return false;
}
bool outlived_by_parameter(Type type, size_t position, const Parameter *p) {
    for (;;) {
        if (type.kind == FUNCTION_TYPE) {
            return false;
        }
        const RegionPart in = region_part(type, position);
        if (in.nth == SIZE_MAX) {
            break;
        }
        type = type_part(type, in.nth);
        position = in.position;
    }
    if (reference(type)) {
        return stands_in(*element_of(type), p);
    }
    const Record *r = record_if_any(type);
    for (size_t i = 0; r && i < r->generics.count; ++i) {
        if (r->generics.params[i]->lent && stands_in(r->generics.args[i].type, p)) {
            return true;
        }
    }
    return false;
}

RegionInfo region_info(Type type, size_t position) {
    RegionInfo info = {.outer = SIZE_MAX};
    // Where the regions of `type` start among those of the one that is asked of.
    size_t start = 0;
    while (type.kind != FUNCTION_TYPE) {
        const RegionPart in = region_part(type, position);
        const bool dynamic = type.kind == DYN_TYPE;
        const bool declared = record_if_any(type) && type.kind != TUPLE_TYPE && !is_closure(type);
        const Record *r = declared ? named_record(type) : NULL;
        if (in.nth == SIZE_MAX) {
            info.of = type;
            info.hides = dynamic || (r && r->item->value.record->hides);
            info.invariant = info.invariant || (r && r->item->value.record->invariant);
            return info;
        }
        const Type part = type_part(type, in.nth);
        if (reference(type)) {
            info.outer = start;
        }
        // Nothing replaces the value behind a `&mut dyn` or a `*mut fn`, whose size is not known,
        // so what it holds may be taken to live shorter.
        const bool replaces = (type.kind == MUT_REF || type.kind == MUT_PTR) &&
                              part.kind != DYN_TYPE && part.kind != FUNCTION_TYPE;
        info.invariant = info.invariant || replaces || dynamic;
        if (r) {
            const Parameter *p = r->generics.params[in.nth];
            if (own_region(type) && p->lent) {
                info.outer = start;
            }
            info.invariant = info.invariant || p->invariant;
        }
        start += position - in.position;
        position = in.position;
        type = part;
    }
    const Function *f = signature_of(type);
    info.of = type;
    if (!position) {
        info.hides = true;
        return info;
    }
    const RegionPart in = signature_part(f, f->given[position - 1]);
    if (in.nth) {
        info.invariant = true;
        return info;
    }
    const RegionInfo part = region_info(f->result, in.position);
    info.invariant = info.invariant || part.invariant;
    info.hides = part.hides;
    info.of = part.of;
    return info;
}
