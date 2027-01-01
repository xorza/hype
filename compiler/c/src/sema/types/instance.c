#include "instance.h"
#include "associated.h"
#include "base/arena.h"
#include "base/intern.h"
#include "callable.h"
#include "dynamic.h"
#include "layout.h"
#include "regions.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/on_demand.h"
#include "sema/value/literal.h"
#include "solve.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "stated.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"
#include "unify.h"
#include <assert.h>
#include <string.h>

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
bool valid_instance_arguments(Generics g) {
    for (size_t i = 0; i < g.count; ++i) {
        if (g.params[i]->invalid_bound || incomplete_layout(g.args[i].type)) {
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
Nested argument_types(Generics g) {
    Nested list = 0;
    for (size_t i = 0; i < g.count; i++) {
        if (g.params[i]->node->kind != N_VALUE_PARAM) {
            list = count_nested(list, g.args[i].type);
        }
    }
    return list;
}
// `type` as a part of the name of another. In a symbol it is whole, however large, as no two types
// have one symbol.
static Type qualified_part(Arena *arena, const Checked *checked, Type type, TypeNaming naming) {
    if (naming == TYPE_SYMBOL || !unsaid(type)) {
        type.name = qualified_type(arena, checked, type, naming);
    }
    if (naming == TYPE_SYMBOL) {
        type.nested = 0;
    }
    return type;
}
static const char *qualified_instance(Arena *arena, const Checked *checked, const char *name,
                                      Generics args, TypeNaming naming) {
    if (oversized_list(argument_types(args))) {
        return instance_name(arena, name, args);
    }
    Generics g = fresh_arguments(arena, args);
    for (size_t i = 0; i < g.count; ++i) {
        g.args[i] = args.args[i];
        g.args[i].type = qualified_part(arena, checked, args.args[i].type, naming);
    }
    return instance_name(arena, name, g);
}
static const char *symbol_path(Arena *arena, const Function *f, const Checked *program) {
    if (f->enclosing) {
        const Function *parent = f->enclosing;
        const char *suffix = f->qualified + strlen(parent->qualified);
        return COMBINE(arena, symbol_name(arena, parent, program), suffix);
    }
    const char *full = f->qualified;
    if (f->implementation) {
        const Bound *bound = &f->implementation->header;
        const Item *item = bound->trait->item;
        const char *self = qualified_type(arena, program, bound->args.args[0].type, TYPE_SYMBOL);
        const char *trait = qualified_instance(
            arena, program, qualified_name(arena, program, item->module, item->name),
            trait_arguments(bound), TYPE_SYMBOL);
        const char *name = copy_text(arena, spelling(f->module->syntax, token_of(f->node, R_NAME)));
        full = qualified_name(arena, program, f->module,
                              COMBINE(arena, "<", self, " as ", trait, ">.", name));
    }
    return full;
}
const char *symbol_name(Arena *arena, const Function *f, const Checked *program) {
    const char *path = symbol_path(arena, f->origin ? f->origin : f, program);
    return f->origin ? qualified_instance(arena, program, path, f->generics, TYPE_SYMBOL) : path;
}

const char *qualified_type(Arena *arena, const Checked *checked, Type type, TypeNaming naming) {
    if (oversized(type.nested)) {
        return type.name;
    }
    if (element_if_any(type)) {
        const Type element = qualified_part(arena, checked, *element_of(type), naming);
        if (type.kind == ARRAY_TYPE) {
            return array_of(
                       arena, element,
                       (Argument){.bits = array_length(type), .symbol = parameter_if_any(type)})
                .name;
        }
        return type.kind == SLICE_TYPE ? slice_of(arena, element).name
                                       : reference_to(arena, type.kind, element).name;
    }
    if (has_signature(type)) {
        Function f = *signature_of(type);
        f.params = NEW(arena, Binding, f.arity);
        for (size_t i = 0; i < f.arity; ++i) {
            f.params[i] = signature_of(type)->params[i];
            f.params[i].type = qualified_part(arena, checked, f.params[i].type, naming);
        }
        f.result = qualified_part(arena, checked, f.result, naming);
        const char *base =
            thread_type(arena, signature_type(arena, &f, checked), type.threads).name;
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
        const Record *tuple = named_record(type);
        Member *fields = NEW(arena, Member, tuple->count);
        for (size_t i = 0; i < tuple->count; ++i) {
            fields[i] = tuple->members[i];
            fields[i].type = qualified_part(arena, checked, fields[i].type, naming);
        }
        return tuple_type(arena, fields, tuple->count).name;
    }
    const Item *item = NULL;
    Generics original = {0};
    if (bound_if_any(type)) {
        item = object_bound(type)->trait->item;
        original = trait_arguments(object_bound(type));
    } else if (record_if_any(type) && named_record(type)->item) {
        item = named_record(type)->item;
        original = named_record(type)->generics;
    } else {
        return type.name;
    }
    const char *head = is_closure(type) ? symbol_path(arena, named_record(type)->closure, checked)
                                        : qualified_name(arena, checked, item->module, item->name);
    const char *name = qualified_instance(arena, checked, head, original, naming);
    if (!bound_if_any(type)) {
        return name;
    }
    type.name = COMBINE(arena, "dyn ", name);
    return thread_type(arena, type, type.threads).name;
}
const char *instance_name(Arena *arena, const char *name, Generics g) {
    if (!g.count) {
        return name;
    }
    if (oversized_list(argument_types(g))) {
        return COMBINE(arena, name, "<…>");
    }
    Buffer out = {.arena = arena};
    write_string(&out, name);
    repeat(&out, '<', 1);
    for (size_t i = 0; i < g.count; i++) {
        if (i) {
            write_string(&out, ", ");
        }
        if (is_stated(g.params[i])) {
            write_string(&out, g.params[i]->name);
            write_string(&out, " = ");
        }
        const Argument arg = g.args[i];
        if (arg.type.kind == UNKNOWN && !arg.symbol) {
            write_string(&out, "_");
        } else if (arg.symbol) {
            write_string(&out, arg.symbol->name);
        } else if (g.params[i]->node->kind == N_VALUE_PARAM) {
            if (arg.text) {
                show_text(&out, *arg.text);
            } else {
                show_literal(&out, arg.type, arg.bits);
            }
        } else {
            write_string(&out, nested_type_name(arg.type));
        }
    }
    repeat(&out, '>', 1);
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
        const Bound *wanted = object_bound(pattern), *bound = bound_if_any(actual);
        if (bound && bound->trait == wanted->trait && same_stated(wanted->args, bound->args)) {
            infer_arguments(g, trait_arguments(wanted), trait_arguments(bound));
        }
        return;
    }
    if (has_signature(pattern)) {
        const Function *a = signature_of(pattern), *b = signature_of(actual);
        if (a->waits == b->waits && a->arity == b->arity) {
            for (size_t i = 0; i < a->arity; i++) {
                infer_type(g, a->params[i].type, b->params[i].type);
            }
            infer_type(g, a->result, b->result);
        }
        return;
    }
    if (!record_if_any(pattern) || !record_if_any(actual) ||
        named_record(pattern)->item != named_record(actual)->item) {
        return;
    }
    if (pattern.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(pattern)->count; i++) {
            const Member *field = &named_record(pattern)->members[i];
            const Member *other = member_of(actual, field->name);
            if (other) {
                infer_type(g, field->type, other->type);
            }
        }
        return;
    }
    infer_arguments(g, named_record(pattern)->generics, named_record(actual)->generics);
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
    if ((!g.count && !pattern.open) || !depends_on_arguments(pattern)) {
        return pattern;
    }
    if (has_signature(pattern)) {
        return substitute_function(arena, g, pattern);
    }
    if (pattern.kind == DYN_TYPE && object_bound(pattern)->args.count > 1) {
        Bound bound = *object_bound(pattern);
        bound.args = substitute_arguments(arena, g, bound.args);
        for (size_t i = 1; i < bound.args.count; i++) {
            if (bound.args.args[i].type.kind == UNKNOWN) {
                return unknown_type();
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
        return arg->type;
    }
    if (element_if_any(pattern)) {
        Type item = substitute(arena, g, *element_of(pattern));
        if (item.kind == UNKNOWN) {
            return unknown_type();
        }
        if (pattern.kind == ARRAY_TYPE) {
            const Argument length = replace_argument(arena, g,
                                                     (Argument){.type = primitive("usize"),
                                                                .symbol = parameter_if_any(pattern),
                                                                .bits = array_length(pattern)});
            return length.type.kind == UNKNOWN ? unknown_type() : array_of(arena, item, length);
        }
        if (pattern.kind == SLICE_TYPE) {
            return slice_of(arena, item);
        }
        return reference_to(arena, pattern.kind, item);
    }
    if (pattern.kind == TUPLE_TYPE) {
        const size_t count = named_record(pattern)->count;
        Member *fields = NEW(arena, Member, count);
        for (size_t i = 0; i < count; i++) {
            fields[i] = named_record(pattern)->members[i];
            fields[i].type = substitute(arena, g, fields[i].type);
            if (fields[i].type.kind == UNKNOWN) {
                return unknown_type();
            }
        }
        return tuple_type(arena, fields, count);
    }
    if (record_if_any(pattern) && named_record(pattern)->generics.count) {
        Generics args = substitute_arguments(arena, g, named_record(pattern)->generics);
        if (!inferred(args)) {
            return unknown_type();
        }
        return record_instance(arena, named_record(pattern)->item->value.record, args);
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
        if (!tuple && !g.params[j]->by_value) {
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
// Whether the member at `index` holds a value of the record itself, or others without an end.
static bool holds_itself(Arena *arena, Record *master, Record *record, size_t index) {
    const Type type = record->members[index].type;
    if (layout_of(type).state == LAID_OUT || field_layout(type, 0) != RECURSIVE_LAYOUT) {
        return false;
    }
    record->recursive = true;
    Member *field = &master->members[index];
    if (master->expanding == 1 && !field->cycle_reported && field->at &&
        field_layout(field->type, 0) == PROJECTED_LAYOUT) {
        field->cycle_reported = true;
        const char *message =
            COMBINE(arena, "this field makes `", record->name,
                    "` hold itself, by what an `impl` gives for its associated type");
        diagnose(master->item->module->syntax, (Problem){.span = field->at->span, .text = message});
    }
    return true;
}
static void find_members(Arena *arena, Record *master, Record *record) {
    if (master->derived) {
        record->state = DERIVING;
        derived_fields(record);
        record->state = READING;
    } else {
        record->members = NEW(arena, Member, master->count);
    }
    for (size_t i = 0; i < master->count; i++) {
        Member *m = &record->members[i];
        *m = master->members[i];
        // One that holds itself has no end, so nothing asks for the rest of its fields.
        m->type = record->recursive ? unknown_type() : substitute(arena, record->generics, m->type);
        if (oversized(m->type.nested)) {
            diagnose(master->item->module->syntax,
                     (Problem){.span = m->at->span, .text = "the type of this is " OVERSIZED});
            m->type = unknown_type();
        }
        if (master->closure && record->captured_types <= TYPE_NODES_MAX) {
            record->captured_types += written_types(m->type);
        }
        record->needs_drop = record->needs_drop || needs_drop(m->type);
        if (!record->recursive && holds_itself(arena, master, record, i)) {
            record->layout = (Layout){.alignment = 1};
        }
    }
}
// Whether the size of a type is not known yet, as of a declaration whose fields are being read. An
// instance that is being filled is waited for by none: what comes to it again holds itself.
static bool waits_for_layout(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (!layout_of(type).alignment) {
        return true;
    }
    const Record *r = record_if_any(type);
    return r && r->item && r == r->item->value.record && r->state != COMPLETE;
}
static void fill_tuple(Record *record) {
    record->unfilled = false;
    for (size_t i = 0; i < record->count; i++) {
        const Type type = record->members[i].type;
        record->needs_drop = record->needs_drop || needs_drop(type);
        // A tuple can be written before what it holds is declared.
        record->unfilled = record->unfilled || waits_for_layout(type);
    }
    if (!record->unfilled) {
        (void)layout_fields(record);
    }
}
// Something that says which fields `record` has asks for them. What it holds is not known then, so
// nothing is answered with those that are read.
static void needs_itself(Record *record) {
    if (record->invalid_fields) {
        return;
    }
    record->invalid_fields = true;
    record->incomplete = true;
    record->layout = (Layout){.alignment = 1};
    const Module *m = record->item->module;
    diagnose(m->syntax, (Problem){.span = record->item->at->span,
                                  .text = COMBINE(m->syntax->arena, "which fields `", record->name,
                                                  "` has hangs on its own fields")});
}
void fill(Record *record) {
    if (record->state == DERIVING) {
        needs_itself(record);
        return;
    }
    if (!record->item) {
        fill_tuple(record);
        return;
    }
    Record *master = record->item->value.record;
    if (record == master) {
        record->unfilled = false;
        (void)layout_fields(record);
        return;
    }
    // What an `impl` gives for an associated type may name a value.
    if (master->state != COMPLETE || !has_read(master->item->module->scope->checked, NAMES_READ)) {
        return;
    }
    // A pointer can name this instance before one of its by-value arguments has a layout.
    for (size_t i = 0; i < record->generics.count; i++) {
        if (record->generics.params[i]->by_value &&
            waits_for_layout(record->generics.args[i].type)) {
            return;
        }
    }
    if (master->expanding >= 128 || oversized(argument_types(record->generics))) {
        record->layout = (Layout){.alignment = 1};
        record->recursive = master->expanding >= 128;
        record->unfilled = false;
        record->state = COMPLETE;
        return;
    }
    Arena *arena = master->item->module->syntax->arena;
    ++master->expanding;
    record->unfilled = false;
    record->state = READING;
    record->count = master->count;
    record->variant_count = master->variant_count;
    record->variants = master->variants;
    record->non_exhaustive = master->non_exhaustive;
    record->sealed = master->sealed;
    record->c_layout = master->c_layout;
    record->invalid_fields = !known_fields_of(master);
    record->derived = master->derived;
    record->closure = master->closure;
    find_members(arena, master, record);
    if (!record->recursive) {
        (void)layout_fields(record);
    }
    record->state = COMPLETE;
    --master->expanding;
}
uint64_t arguments_hash(Generics g) {
    uint64_t hash = g.count;
    for (size_t i = 0; i < g.count; i++) {
        const Argument *const arg = &g.args[i];
        hash = hashed(hashed(hash, arg->bits), (uint64_t)(uintptr_t)arg->symbol);
        hash = hashed(hash, type_hash(arg->type));
    }
    return hash;
}
static Interner *instances(Arena *arena, Interner **table) {
    if (!*table) {
        *table = NEW(arena, Interner, 1);
        **table = (Interner){0};
    }
    return *table;
}
static bool record_has(const void *record, const void *args) {
    return same_arguments(((const Record *)record)->generics, *(const Generics *)args);
}
static Record *intern_record(Arena *arena, Record *master, Generics args) {
    assert(master);
    if (same_arguments(master->generics, args)) {
        return master;
    }
    const uint64_t hash = arguments_hash(args);
    Record *r = master->instances ? interned(master->instances, hash, record_has, &args) : NULL;
    if (!r) {
        r = NEW(arena, Record, 1);
        *r = (Record){.item = master->item,
                      .generics = args,
                      .name = instance_name(arena, master->item->name, args),
                      .derived = master->derived,
                      .closure = master->closure,
                      .unfilled = true};
        intern(arena, instances(arena, &master->instances), hash, r);
    }
    return r;
}
Type record_instance(Arena *arena, Record *master, Generics args) {
    Record *r = intern_record(arena, master, args);
    return (Type){.kind = r->item->node->kind == N_ENUM ? ENUM_TYPE : STRUCT_TYPE,
                  .data.record = r,
                  .name = r->name,
                  .nested = argument_types(r->generics),
                  .open = open_arguments(r->generics)};
}
static bool function_has(const void *function, const void *args) {
    return same_arguments(((const Function *)function)->generics, *(const Generics *)args);
}
Function *function_instance(Arena *arena, Function *master, Generics args) {
    assert(!master->origin);
    if (!args.count) {
        return master;
    }
    const uint64_t hash = arguments_hash(args);
    Function *f = master->instances ? interned(master->instances, hash, function_has, &args) : NULL;
    if (f) {
        return f;
    }
    f = NEW(arena, Function, 1);
    // What is found as a body is checked, lowered or reached is of each alone.
    *f = (Function){.name = instance_name(arena, master->name, args),
                    .qualified = instance_name(arena, master->qualified, args),
                    .package = master->package,
                    .module = master->module,
                    .node = master->node,
                    .result = substitute(arena, args, master->result),
                    .owner = substitute(arena, args, master->owner),
                    .generics = args,
                    .origin = master,
                    .contract = master->contract,
                    .enclosing = master->enclosing,
                    .callable = master->callable,
                    .given_count = master->given_count,
                    .given = master->given,
                    .arity = master->arity,
                    .index = SIZE_MAX,
                    .impl_count = master->impl_count,
                    .trait = master->trait,
                    .effect_owner = master->effect_owner,
                    .effects = master->effects,
                    .implementation = master->implementation,
                    .default_of = master->default_of,
                    .intrinsic = master->intrinsic,
                    .waits = master->waits,
                    .panics_at_caller = master->panics_at_caller,
                    .unheld = master->unheld,
                    .invalid = master->invalid,
                    .misfit = master->misfit,
                    .invalid_signature = master->invalid_signature,
                    .invalid_value = master->invalid_value,
                    .unread_signature = master->unread_signature,
                    .missing_body = master->missing_body,
                    .reflecting = master->reflecting,
                    .constant = master->constant};
    f->params = NEW(arena, Binding, master->arity);
    for (size_t i = 0; i < master->arity; i++) {
        f->params[i] = master->params[i];
        f->params[i].outer = i ? &f->params[i - 1] : NULL;
        f->params[i].previous = f->params[i].outer;
        f->params[i].function = f;
        f->params[i].type = substitute(arena, args, f->params[i].type);
    }
    intern(arena, instances(arena, &master->instances), hash, f);
    return f;
}

Generics trait_arguments(const Bound *bound) {
    Generics args = bound->args;
    assert(args.count);
    ++args.args;
    ++args.params;
    --args.count;
    return args;
}

bool wraps(Type type, Lang lang) {
    if (!is_lang(type, lang)) {
        return false;
    }
    const Record *r = record_of(type);
    return r->variant_count == 2 && r->variants[0].count == 1 &&
           r->variants[1].count == (lang == LI_RESULT ? 1U : 0U);
}

Type success_type(Type result) {
    if (wraps(result, LI_RESULT) || wraps(result, LI_OPTION)) {
        return record_of(result)->members[0].type;
    }
    return result;
}
