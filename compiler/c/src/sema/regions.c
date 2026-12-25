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
        const Function *f = type.signature;
        count += 1 + region_count(f->result);
        for (size_t i = 0; i < f->arity; i++) {
            count += region_count(f->params[i].type);
        }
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
        --position;
        const Function *a = pattern.signature, *b = type.signature;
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

size_t field_region(Type owner, const Member *field, size_t position) {
    const Record *r = owner.record;
    if (owner.kind == TUPLE_TYPE || r->closure) {
        for (size_t j = 0; j < field->index; j++) {
            position += region_count(r->members[j].type);
        }
        return position;
    }
    const Record *master = r->item->value.record;
    if (field->index >= master->count) {
        return 0;
    }
    const Type pattern = master->members[field->index].type;
    const SourceRegion found = declared_region(pattern, field->type, position, r->generics);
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
