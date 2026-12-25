#include "instance.h"
#include "callable.h"
#include "dynamic.h"
#include "inference.h"
#include "regions.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

static const Type unknown = {.name = "?"};
Generics fresh_arguments(Arena *arena, Generics parameters) {
    if (parameters.count) {
        parameters.args = NEW(arena, Argument, parameters.count);
        memset(parameters.args, 0, parameters.count * sizeof(Argument));
    }
    return parameters;
}
static Argument *slot(Generics g, const Parameter *p) {
    if (!p || p->index >= g.count || g.params[p->index] != p) {
        return NULL;
    }
    return &g.args[p->index];
}
const Argument *argument_for(Generics g, const Parameter *param) {
    while (param && param->reflected) {
        param = param->reflected->owner;
    }
    return slot(g, param);
}
bool inferred(Generics g) {
    for (size_t i = 0; i < g.count; ++i) {
        if (g.args[i].type.kind == UNKNOWN) {
            return false;
        }
    }
    return true;
}
bool same_argument(Argument a, Argument b) {
    return a.bits == b.bits && a.symbol == b.symbol && same_type(a.type, b.type);
}
bool same_arguments(Generics a, Generics b) {
    if (a.count != b.count) {
        return false;
    }
    for (size_t i = 0; i < a.count; i++) {
        if (!same_argument(a.args[i], b.args[i])) {
            return false;
        }
    }
    return true;
}
uint32_t argument_types(Generics g) {
    uint32_t count = 0;
    for (size_t i = 0; i < g.count && count <= TYPE_LIMIT; i++) {
        if (g.params[i]->node->kind != N_VALUE_PARAM) {
            count = count_nested(count, g.args[i].type);
        }
    }
    return count;
}
static const char *qualified_instance(Arena *arena, const Checked *checked, const char *name,
                                      Generics args, TypeNaming naming) {
    Generics g = fresh_arguments(arena, args);
    for (size_t i = 0; i < g.count; ++i) {
        g.args[i] = args.args[i];
        g.args[i].type.name = qualified_type(arena, checked, args.args[i].type, naming);
    }
    return instance_name(arena, name, g);
}
static const char *symbol_path(Arena *arena, const Function *f, const Checked *program) {
    if (f->enclosing) {
        const Function *parent = f->enclosing;
        const char *suffix = f->qualified + strlen(parent->qualified);
        return combine(arena, symbol_name(arena, parent, program), suffix, "");
    }
    const char *full = f->qualified;
    if (f->implementation) {
        const Bound *bound = &f->implementation->header;
        const Item *item = bound->trait->item;
        const char *self = qualified_type(arena, program, bound->args.args[0].type, TYPE_SYMBOL);
        const char *trait = qualified_instance(
            arena, program, qualified_name(arena, program, item->module, item->name),
            trait_arguments(bound), TYPE_SYMBOL);
        const char *prefix = combine(arena, combine(arena, "<", self, " as "), trait, ">.");
        const char *name =
            copy_text(arena, spelling(&f->module->syntax, token_of(f->node, R_NAME)));
        full = qualified_name(arena, program, f->module, combine(arena, prefix, name, ""));
    }
    return full;
}
const char *symbol_name(Arena *arena, const Function *f, const Checked *program) {
    const char *path = symbol_path(arena, f->origin ? f->origin : f, program);
    return f->origin ? qualified_instance(arena, program, path, f->generics, TYPE_SYMBOL) : path;
}

const char *qualified_type(Arena *arena, const Checked *checked, Type type, TypeNaming naming) {
    if (type.nested >= TYPE_LIMIT) {
        return type.name;
    }
    if (element_if_any(type)) {
        Type element = *element_of(type);
        element.name = qualified_type(arena, checked, element, naming);
        if (type.kind == ARRAY_TYPE) {
            return array_of(
                       arena, element,
                       (Argument){.bits = array_length(type), .symbol = parameter_if_any(type)})
                .name;
        }
        return type.kind == SLICE_TYPE ? slice_of(arena, element).name
                                       : reference_to(arena, type.kind, element).name;
    }
    if (type.kind == FUNCTION_TYPE) {
        Function f = *signature_of(type);
        f.params = NEW(arena, Binding, f.arity);
        for (size_t i = 0; i < f.arity; ++i) {
            f.params[i] = signature_of(type)->params[i];
            f.params[i].type.name = qualified_type(arena, checked, f.params[i].type, naming);
        }
        f.result.name = qualified_type(arena, checked, f.result, naming);
        const char *base = thread_type(arena, signature_type(arena, &f), type.threads).name;
        if (naming != TYPE_SYMBOL || !f.given_count) {
            return base;
        }
        Buffer name = {.arena = arena};
        write_string(&name, base);
        const size_t results = region_count(f.result);
        size_t i = 0;
        while (i < f.given_count) {
            const bool result = f.given[i] < results;
            write_string(&name, result ? " given result(" : " given params(");
            for (size_t start = i; i < f.given_count && (f.given[i] < results) == result; i++) {
                if (i != start) {
                    write_string(&name, ", ");
                }
                decimal(&name, f.given[i] - (result ? 0 : results));
            }
            repeat(&name, ')', 1);
        }
        repeat(&name, 0, 1);
        return name.data;
    }
    if (type.kind == TUPLE_TYPE) {
        const Record *tuple = record_of(type);
        Member *fields = NEW(arena, Member, tuple->count);
        for (size_t i = 0; i < tuple->count; ++i) {
            fields[i] = tuple->members[i];
            fields[i].type.name = qualified_type(arena, checked, fields[i].type, naming);
        }
        return tuple_type(arena, fields, tuple->count).name;
    }
    const Item *item = NULL;
    Generics original = {0};
    if (bound_if_any(type)) {
        item = object_bound(type)->trait->item;
        original = trait_arguments(object_bound(type));
    } else if (record_if_any(type) && record_of(type)->item) {
        item = record_of(type)->item;
        original = record_of(type)->generics;
    } else {
        return type.name;
    }
    const char *head = is_closure(type) ? symbol_path(arena, record_of(type)->closure, checked)
                                        : qualified_name(arena, checked, item->module, item->name);
    const char *name = qualified_instance(arena, checked, head, original, naming);
    if (!bound_if_any(type)) {
        return name;
    }
    type.name = combine(arena, "dyn ", name, "");
    return thread_type(arena, type, type.threads).name;
}
const char *instance_name(Arena *arena, const char *name, Generics g) {
    if (!g.count) {
        return name;
    }
    if (argument_types(g) > TYPE_LIMIT) {
        return combine(arena, name, "[…]", "");
    }
    Buffer out = {.arena = arena};
    write_string(&out, name);
    repeat(&out, '[', 1);
    for (size_t i = 0; i < g.count; i++) {
        if (i) {
            write_string(&out, ", ");
        }
        const Argument arg = g.args[i];
        if (arg.type.kind == UNKNOWN && !arg.symbol) {
            write_string(&out, "_");
        } else if (arg.symbol) {
            write_string(&out, arg.symbol->name);
        } else if (g.params[i]->node->kind == N_VALUE_PARAM) {
            show_literal(&out, arg.type, arg.bits);
        } else {
            write_type_part(&out, arg.type, TYPE_ARGUMENT);
        }
    }
    repeat(&out, ']', 1);
    repeat(&out, 0, 1);
    return out.data;
}
static void infer_arg(Generics g, const Parameter *p, Argument value) {
    Argument *dest = slot(g, p);
    if (dest && dest->type.kind == UNKNOWN) {
        *dest = value;
    }
}
static void infer_type(Generics g, Type pattern, Type actual) {
    if (!g.count || actual.kind == UNKNOWN) {
        return;
    }
    if (pattern.kind == TYPE_PARAM) {
        infer_arg(g, parameter_if_any(pattern), (Argument){.type = actual});
        return;
    }
    if (pattern.kind != actual.kind && !(reference(pattern) && reference(actual)) &&
        !(pointer(pattern) && (reference(actual) || pointer(actual))) &&
        !(pattern.kind == SLICE_TYPE && actual.kind == ARRAY_TYPE)) {
        return;
    }
    if (element_if_any(pattern)) {
        if (pattern.kind == ARRAY_TYPE && parameter_if_any(pattern)) {
            infer_arg(g, parameter_if_any(pattern),
                      (Argument){.type = primitive("usize"),
                                 .bits = array_length(actual),
                                 .symbol = parameter_if_any(actual)});
        }
        infer_type(g, *element_of(pattern), *element_of(actual));
        return;
    }
    if (pattern.kind == DYN_TYPE) {
        const Bound *bound = dynamic_bound(actual, object_bound(pattern)->trait);
        if (bound) {
            infer_arguments(g, trait_arguments(object_bound(pattern)), trait_arguments(bound));
        }
        return;
    }
    if (pattern.kind == FUNCTION_TYPE) {
        const Function *a = signature_of(pattern), *b = signature_of(actual);
        if (a->arity == b->arity) {
            for (size_t i = 0; i < a->arity; i++) {
                infer_type(g, a->params[i].type, b->params[i].type);
            }
            infer_type(g, a->result, b->result);
        }
        return;
    }
    if (!record_if_any(pattern) || !record_if_any(actual) ||
        record_of(pattern)->item != record_of(actual)->item) {
        return;
    }
    if (pattern.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(pattern)->count; i++) {
            const Member *field = &record_of(pattern)->members[i];
            const Member *other = member_of(actual, field->name);
            if (other) {
                infer_type(g, field->type, other->type);
            }
        }
        return;
    }
    infer_arguments(g, record_of(pattern)->generics, record_of(actual)->generics);
}
void infer(Generics g, Type pattern, Type actual) {
    if (actual.kind != NEVER) {
        infer_type(g, pattern, actual);
    }
}
void infer_arguments(Generics g, Generics from, Generics to) {
    assert(from.count == to.count);
    for (size_t i = 0; i < from.count; i++) {
        if (from.args[i].symbol) {
            infer_arg(g, from.args[i].symbol, to.args[i]);
        } else {
            infer_type(g, from.args[i].type, to.args[i].type);
        }
    }
}

static Argument replace_argument(Arena *arena, Generics g, Argument arg) {
    arg = resolve_value(arg);
    const Argument *value = argument_for(g, arg.symbol);
    if (value) {
        return resolve_value(*value);
    }
    arg.type = substitute(arena, g, arg.type);
    return arg;
}
Generics substitute_arguments(Arena *arena, Generics g, Generics original) {
    Generics args = fresh_arguments(arena, original);
    for (size_t i = 0; i < args.count; i++) {
        args.args[i] = replace_argument(arena, g, original.args[i]);
    }
    return args;
}
Type substitute(Arena *arena, Generics g, Type pattern) {
    if (pattern.kind == INFER_TYPE || unbound_number(pattern)) {
        return resolve_type(arena, pattern);
    }
    if (!g.count && !pattern.variable) {
        return pattern;
    }
    if (pattern.kind == FUNCTION_TYPE) {
        return substitute_function(arena, g, pattern);
    }
    if (pattern.kind == DYN_TYPE && object_bound(pattern)->args.count > 1) {
        Bound bound = *object_bound(pattern);
        bound.args = substitute_arguments(arena, g, bound.args);
        for (size_t i = 1; i < bound.args.count; i++) {
            if (bound.args.args[i].type.kind == UNKNOWN) {
                return unknown;
            }
        }
        return thread_type(arena, object_type(arena, bound), pattern.threads);
    }
    if (pattern.kind == TYPE_PARAM) {
        if (type_parameter(pattern)->projection) {
            return specialize_assoc(arena, parameter_if_any(pattern), g);
        }
        const Argument *arg = argument_for(g, parameter_if_any(pattern));
        if (!arg) {
            return pattern;
        }
        return arg->type.kind == UNKNOWN ? unknown : materialize_argument(arena, arg->type);
    }
    if (element_if_any(pattern)) {
        Type item = substitute(arena, g, *element_of(pattern));
        if (item.kind == UNKNOWN) {
            return unknown;
        }
        if (pattern.kind == ARRAY_TYPE) {
            const Argument length = replace_argument(arena, g,
                                                     (Argument){.type = primitive("usize"),
                                                                .symbol = parameter_if_any(pattern),
                                                                .bits = array_length(pattern)});
            return length.type.kind == UNKNOWN ? unknown : array_of(arena, item, length);
        }
        if (pattern.kind == SLICE_TYPE) {
            return slice_of(arena, item);
        }
        return reference_to(arena, pattern.kind, item);
    }
    if (pattern.kind == TUPLE_TYPE) {
        const size_t count = record_of(pattern)->count;
        Member *fields = NEW(arena, Member, count);
        for (size_t i = 0; i < count; i++) {
            fields[i] = record_of(pattern)->members[i];
            fields[i].type = substitute(arena, g, fields[i].type);
            if (fields[i].type.kind == UNKNOWN) {
                return unknown;
            }
        }
        return tuple_type(arena, fields, count);
    }
    if (record_if_any(pattern) && record_of(pattern)->generics.count) {
        Generics args = substitute_arguments(arena, g, record_of(pattern)->generics);
        if (!inferred(args)) {
            return unknown;
        }
        Record *master = record_of(pattern)->item->value.record;
        if (master->derived && record_of(pattern)->state == UNREAD) {
            return reserve_instance(arena, master, args);
        }
        return record_instance(arena, master, args);
    }
    return pattern;
}
typedef enum { FINITE_LAYOUT, PROJECTED_LAYOUT, RECURSIVE_LAYOUT } FieldLayout;
static FieldLayout field_layout(Type type, size_t depth) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM && type_parameter(type)->projection) {
        return PROJECTED_LAYOUT;
    }
    const Record *r = record_if_any(type);
    if (!r) {
        return FINITE_LAYOUT;
    }
    if (r->recursive || r->state == READING || depth == 128) {
        return RECURSIVE_LAYOUT;
    }
    const Generics g = r->generics;
    const bool tuple = type.kind == TUPLE_TYPE;
    const size_t count = tuple ? r->count : g.count;
    FieldLayout found = FINITE_LAYOUT;
    for (size_t j = 0; j < count; j++) {
        if (!tuple && g.params[j]->indirect) {
            continue;
        }
        Type component = tuple ? r->members[j].type : g.args[j].type;
        const FieldLayout part = field_layout(component, depth + 1);
        if (part == RECURSIVE_LAYOUT) {
            return part;
        }
        if (part == PROJECTED_LAYOUT) {
            found = part;
        }
    }
    return found;
}
static void invalid_layout(Arena *arena, Record *master, Record *record) {
    record->layout = (Layout){SIZE_MAX, 1};
    for (size_t i = 0; i < record->count; i++) {
        Member *field = &master->members[i];
        if (field_layout(record->members[i].type, 0) != RECURSIVE_LAYOUT) {
            continue;
        }
        record->recursive = true;
        if (master->expanding == 1 && !field->cycle_reported && field->at &&
            field_layout(field->type, 0) == PROJECTED_LAYOUT) {
            field->cycle_reported = true;
            const char *message =
                combine(arena, "this field makes `", record->name,
                        "` hold itself, by what an `impl` gives for its associated type");
            diagnose(&master->item->module->syntax,
                     (Problem){.span = field->at->span, .text = message});
        }
    }
}
static bool holds_itself(const Record *record) {
    for (size_t i = 0; i < record->count; i++) {
        if (field_layout(record->members[i].type, 0) == RECURSIVE_LAYOUT) {
            return true;
        }
    }
    return false;
}
static void fill(Arena *arena, Record *master, Record *record) {
    if (record->state != UNREAD || master->state != COMPLETE) {
        return;
    }
    // A pointer can name this instance before one of its by-value arguments has a layout.
    for (size_t i = 0; i < record->generics.count; i++) {
        if (!record->generics.params[i]->indirect &&
            !layout_of(record->generics.args[i].type).alignment) {
            return;
        }
    }
    if (master->expanding >= 128 || argument_types(record->generics) >= TYPE_LIMIT) {
        record->layout = (Layout){SIZE_MAX, 1};
        record->recursive = master->expanding >= 128;
        record->state = COMPLETE;
        return;
    }
    ++master->expanding;
    record->state = READING;
    record->count = master->count;
    record->variant_count = master->variant_count;
    record->variants = master->variants;
    record->non_exhaustive = master->non_exhaustive;
    record->c_layout = master->c_layout;
    record->invalid_fields = master->invalid_fields;
    record->must_close = master->must_close;
    record->derived = master->derived;
    record->closure = master->closure;
    for (size_t i = 0; i < record->generics.count; ++i) {
        if (holds_reference(record->generics.args[i].type)) {
            record->holds_ref = true;
            break;
        }
    }
    if (master->derived) {
        derived_fields(record);
    } else {
        record->members = NEW(arena, Member, master->count);
    }
    for (size_t i = 0; i < master->count; i++) {
        Member *m = &record->members[i];
        *m = master->members[i];
        m->type = substitute(arena, record->generics, m->type);
        record->holds_ref = record->holds_ref || holds_reference(m->type);
        record->holds_open = record->holds_open || must_close(m->type);
        record->needs_drop = record->needs_drop || needs_drop(m->type);
    }
    if (!layout_fields(record) || (record->incomplete && holds_itself(record))) {
        invalid_layout(arena, master, record);
    }
    record->state = COMPLETE;
    --master->expanding;
}
void fill_instances(Arena *arena, Record *master) {
    for (Record *r = master->instances; r; r = r->instances) {
        fill(arena, master, r);
    }
}
static Record *intern_record(Arena *arena, Record *master, Generics args) {
    assert(master);
    Record *r = master;
    while (r && !same_arguments(r->generics, args)) {
        r = r->instances;
    }
    if (!r) {
        r = NEW(arena, Record, 1);
        *r = (Record){.item = master->item,
                      .generics = args,
                      .name = instance_name(arena, master->item->name, args),
                      .instances = master->instances};
        master->instances = r;
    }
    return r;
}
static Type instance_type(const Record *r) {
    return (Type){.kind = r->item->node->kind == N_ENUM ? ENUM_TYPE : STRUCT_TYPE,
                  .data.record = r,
                  .name = r->name,
                  .nested = argument_types(r->generics),
                  .variable = open_argument(r->generics)};
}
// A call that only names a type need not run the loops that build its fields.
Type materialize_argument(Arena *arena, Type type) {
    const Record *r = record_if_any(type);
    if (r && r->state == UNREAD && r->item && r->item->value.record->derived) {
        return record_instance(arena, r->item->value.record, r->generics);
    }
    return type;
}
Type reserve_instance(Arena *arena, Record *master, Generics args) {
    return instance_type(intern_record(arena, master, args));
}
Type record_instance(Arena *arena, Record *master, Generics args) {
    Record *r = intern_record(arena, master, args);
    if (r != master) {
        fill(arena, master, r);
    }
    return instance_type(r);
}
Function *function_instance(Arena *arena, Function *master, Generics args) {
    assert(!master->origin);
    if (!args.count) {
        return master;
    }
    for (Function *f = master->instances; f; f = f->instances) {
        if (same_arguments(f->generics, args)) {
            return f;
        }
    }
    Function *f = NEW(arena, Function, 1);
    *f = *master;
    f->name = instance_name(arena, master->name, args);
    f->qualified = instance_name(arena, master->qualified, args);
    f->result = substitute(arena, args, master->result);
    f->owner = substitute(arena, args, master->owner);
    f->generics = args;
    f->body = NULL;
    f->first_closure = f->last_closure = f->next_closure = NULL;
    f->closure_count = 0;
    f->variables = NULL;
    f->matched = NULL;
    f->obligations = NULL;
    f->params = NEW(arena, Binding, master->arity);
    for (size_t i = 0; i < master->arity; i++) {
        f->params[i] = master->params[i];
        f->params[i].outer = i ? &f->params[i - 1] : NULL;
        f->params[i].previous = f->params[i].outer;
        f->params[i].function = f;
        f->params[i].type = substitute(arena, args, f->params[i].type);
    }
    f->index = SIZE_MAX;
    f->origin = master;
    f->instances = master->instances;
    f->next = NULL;
    f->next_body = NULL;
    f->checking = false;
    f->mir = NULL;
    master->instances = f;
    return f;
}
