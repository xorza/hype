#include "regions.h"
#include "instance.h"
#include "traits.h"

// The references a record declaration writes share one lifetime. Its type arguments
// retain theirs, even when two arguments are instantiated with the same type.
static bool own_region(Type type) {
    const Record *r = type.record;
    return r && r->item && r->item->value.record->holds_ref;
}

static Generics arguments_of(Type type) {
    if (type.record) {
        return type.record->generics;
    }
    if (type.kind == DYN_TYPE) {
        return type.dynamic->args;
    }
    return (Generics){0};
}

size_t region_count(Type type) {
    size_t count = 0;
    while (type.element) {
        if (reference(type)) {
            ++count;
        }
        type = *type.element;
    }
    if (type.kind == FUNCTION_TYPE) {
        count += 1 + type.signature->given_count;
    } else if (type.kind == TUPLE_TYPE || (type.record && type.record->closure)) {
        for (size_t i = 0; i < type.record->count; i++) {
            count += region_count(type.record->members[i].type);
        }
    } else if (type.record || type.kind == DYN_TYPE) {
        count += type.kind == DYN_TYPE || own_region(type) ? 1U : 0U;
        const Generics g = arguments_of(type);
        for (size_t i = type.kind == DYN_TYPE ? 1U : 0U; i < g.count; i++) {
            count += region_count(g.args[i].type);
        }
    }
    return count;
}

static SourceRegion projected_region(const Parameter *param, Type type, size_t pos, Generics args) {
    const Type owner = projection_owner(param);
    if (owner.kind != TYPE_PARAM) {
        return (SourceRegion){0};
    }
    const Argument *argument = argument_for(args, owner.parameter);
    if (!argument) {
        return (SourceRegion){0};
    }
    Type pattern = {0};
    const Association *binding = projection_binding(param, argument->type, &pattern);
    if (!binding || binding->type.kind == UNKNOWN) {
        return (SourceRegion){owner.parameter, pos};
    }
    const SourceRegion result = declared_region(binding->type, type, pos, (Generics){0});
    if (result.parameter) {
        const size_t count = region_count(argument->type);
        for (size_t j = 0; j < count; j++) {
            const SourceRegion input = declared_region(pattern, argument->type, j, (Generics){0});
            if (input.parameter == result.parameter && input.position == result.position) {
                return (SourceRegion){owner.parameter, j};
            }
        }
    }
    return (SourceRegion){.position = SIZE_MAX};
}
SourceRegion declared_region(Type pattern, Type type, size_t position, Generics args) {
    while (pattern.element && type.element) {
        if (reference(type)) {
            if (!position) {
                return (SourceRegion){0};
            }
            --position;
        }
        pattern = *pattern.element;
        type = *type.element;
    }
    if (pattern.kind == INFER_TYPE) {
        return (SourceRegion){.position = SIZE_MAX};
    }
    if (pattern.kind == TYPE_PARAM) {
        if (pattern.parameter->projection) {
            return projected_region(pattern.parameter, type, position, args);
        }
        return (SourceRegion){pattern.parameter, position};
    }
    if (pattern.kind != type.kind) {
        return (SourceRegion){0};
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < type.record->count && i < pattern.record->count; i++) {
            const Type item = type.record->members[i].type;
            const size_t count = region_count(item);
            if (position < count) {
                return declared_region(pattern.record->members[i].type, item, position, args);
            }
            position -= count;
        }
    } else if (type.kind == FUNCTION_TYPE) {
        if (!position) {
            return (SourceRegion){0};
        }
        const Function *a = pattern.signature, *b = type.signature;
        if (position > b->given_count) {
            return (SourceRegion){.position = SIZE_MAX};
        }
        position = b->given[position - 1];
        for (size_t i = 0; i <= a->arity && i <= b->arity; i++) {
            const Type item = i ? b->params[i - 1].type : b->result;
            const size_t count = region_count(item);
            if (position < count) {
                Type from = i ? a->params[i - 1].type : a->result;
                return declared_region(from, item, position, args);
            }
            position -= count;
        }
    } else if (type.record || type.kind == DYN_TYPE) {
        if (type.kind == DYN_TYPE || own_region(type)) {
            if (!position) {
                return (SourceRegion){0};
            }
            --position;
        }
        const Generics a = arguments_of(pattern), b = arguments_of(type);
        for (size_t i = type.kind == DYN_TYPE ? 1U : 0U; i < a.count && i < b.count; i++) {
            const size_t count = region_count(b.args[i].type);
            if (position < count) {
                return declared_region(a.args[i].type, b.args[i].type, position, args);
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
            const SourceRegion source = declared_region(pattern, type, j, (Generics){0});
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
    const Record *r = owner.record;
    if (!found.parameter) {
        return found.position;
    }
    size_t offset = own_region(owner) ? 1U : 0U;
    for (size_t j = 0; j < r->generics.count; j++) {
        if (r->generics.params[j] == found.parameter) {
            return offset + found.position;
        }
        offset += region_count(r->generics.args[j].type);
    }
    return 0;
}
size_t field_region(Type owner, const Member *field, size_t position) {
    const Record *r = owner.record;
    if (owner.kind == TUPLE_TYPE || r->closure) {
        for (size_t j = 0; j < field->index; j++) {
            position += region_count(r->members[j].type);
        }
        return position;
    }
    if (r->derived) {
        const DerivedFields *fields = r->derived;
        if (!fields->offsets ||
            position >= fields->offsets[field->index + 1] - fields->offsets[field->index]) {
            return SIZE_MAX;
        }
        return fields->positions[fields->offsets[field->index] + position];
    }
    const Record *master = r->item->value.record;
    if (field->index >= master->count) {
        return 0;
    }
    const Type pattern = master->members[field->index].type;
    const SourceRegion found = declared_region(pattern, field->type, position, r->generics);
    return in_owner(owner, found);
}
static size_t through_turns(Type owner, SourceRegion from, const Turn *turn) {
    while (from.parameter && from.parameter->reflected) {
        const ReflectedParameter *part = from.parameter->reflected;
        while (turn && turn->loop != part->loop) {
            turn = turn->outer;
        }
        if (!turn || turn->value.kind != REFLECT_FIELD) {
            return SIZE_MAX;
        }
        from.position = field_region(turn->value.owner, turn->value.part.field, from.position);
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
                const SourceRegion found =
                    declared_region(pattern, m->type, j - offsets[i], record->generics);
                positions[j] = through_turns(owner, found, fields.turn);
            }
        }
        if (fields.node) {
            advance(&fields);
        }
    }
}
size_t place_region(const Projection *field, size_t position) {
    for (; field && position != SIZE_MAX; field = field->parent) {
        if (field->kind == FIELD_PATH) {
            position = field_region(field->container, field->member, position);
        } else if (field->kind == DEREF_PATH && !pointer(field->container)) {
            ++position;
        }
    }
    return position;
}
