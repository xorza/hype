#include "marker_kind.h"
#include "sema/check/circle.h"
#include "sema/check/comptime.h"
#include "sema/check/reflection.h"
#include "sema/types/instance.h"
#include "sema/types/layout_order.h"
#include "sema/types/regions.h"
#include <assert.h>

static bool names_format(Type type) {
    if (is_lang(type, LI_FMT)) {
        return true;
    }
    if (element_if_any(type)) {
        return names_format(*element_of(type));
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(type)->count; i++) {
            if (names_format(record_of(type)->members[i].type)) {
                return true;
            }
        }
    } else if (record_if_any(type)) {
        const Generics g = named_record(type)->generics;
        for (size_t i = 0; i < g.count; i++) {
            if (names_format(g.args[i].type)) {
                return true;
            }
        }
    }
    return false;
}
// What a member is under a marker that is not known is not known either.
static bool member_markers(const Syntax *syntax, const Node *member) {
    for (const Node *a = child(member, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(syntax, a) == MARK_UNKNOWN) {
            return false;
        }
    }
    return true;
}
// Gives whether what they are is known: what is wrong with the type of one is of that field alone.
static bool declared_fields(Checker *c, DerivedFields *fields, const Node *members,
                            Tag visibility) {
    const size_t before = c->syntax->error_count;
    size_t of_types = 0;
    bool marked = false;
    const Expansion all = expand_list(c, members, R_MEMBERS);
    size_t count = 0;
    for (Expansion it = all; it.node; advance(&it)) {
        ++count;
    }
    fields->members = NEW(c->arena, Member, count);
    for (Expansion it = all; it.node; advance(&it)) {
        const Node *d = it.node;
        assert(d->kind == N_FIELD_DECL);
        c->turn = it.turn;
        if (!member_markers(c->syntax, d)) {
            marked = true;
            continue;
        }
        const Node *fallback = child(d, R_DEFAULT);
        if (fallback) {
            check_error(
                c, fallback,
                "a field takes no default in a struct whose fields a `comptime` block writes");
            continue;
        }
        const Node *id = required(d, R_NAME);
        if (id->kind != N_NAME && id->kind != N_FIELD) {
            check_error(
                c, id, "a field is named by a name, or by the `name` of a type's field or variant");
            continue;
        }
        const char *name = token_text(c->syntax, id->first);
        if (id->kind == N_NAME) {
            check_name(c->syntax, id->first, name);
        }
        c->exposure = exposed_by(c->module, d, visibility);
        c->field = required(d, R_TY);
        const size_t told = c->syntax->error_count;
        const Type type = read_type(c, c->field);
        of_types += c->syntax->error_count - told;
        const size_t i = fields->count++;
        fields->members[i] =
            (Member){.name = name, .type = type, .at = id->first, .declaration = d, .index = i};
    }
    return !marked && c->syntax->error_count - before == of_types;
}
typedef struct FieldRequest FieldRequest;
struct FieldRequest {
    LayoutNeed *needed;
    Member *member;
    Tag exposure;
    // As it is written, once what orders the declarations before it is read.
    bool read;
    Type type;
    FieldRequest *next;
};
typedef struct Declaration Declaration;
struct Declaration {
    Declaration *parent;
    Record *record;
    Type type;
    Checker checker;
    FieldRequest *first, **tail;
    Tag visibility;
};

static void set_field_type(Checker *c, Record *record, Member *member, Type type) {
    if (names_format(type)) {
        check_error(c, c->field,
                    "a `Fmt` refers to the values of its literal and is held in no field: a "
                    "`String` keeps the text");
        type = unknown_type();
    }
    if (member) {
        member->type = type;
        record->holds_ref = record->holds_ref || holds_reference(type);
    }
}
static void read_fields(Declaration *declaration, Variant *variant, const Node *members) {
    Checker *c = &declaration->checker;
    Record *record = declaration->record;
    const Type type = declaration->type;
    const Tag visibility = declaration->visibility;
    Expansion expansion = variant ? (Expansion){.node = members, .selected = true, .original = true}
                                  : expand_list(c, members, R_MEMBERS);
    size_t fields = 0;
    for (Expansion it = expansion; it.node; advance(&it)) {
        fields += it.selected;
    }
    if (!variant) {
        record->members = NEW(c->arena, Member, fields);
    }
    const size_t expected = record->count + fields;
    const Expansion first = expansion;
    const Item *pending = record->defaults;
    for (; expansion.node; advance(&expansion)) {
        const Node *d = expansion.node;
        Constant *declared = NULL;
        if (pending && pending->node == d) {
            declared = pending->value.constant;
            pending = pending->next;
        }
        c->turn = expansion.turn;
        if (variant && d->kind != N_FIELD_DECL) {
            check_error(c, d,
                        "a variant's fields are written out: a struct's are what a `comptime if` "
                        "or a `comptime for` gives");
            continue;
        }
        assert(d->kind == N_FIELD_DECL);
        if (!member_markers(c->syntax, d)) {
            continue;
        }
        const Node *id = required(d, R_NAME);
        const Token *token = id->first;
        const size_t before = c->syntax->error_count;
        const char *name =
            id->kind == N_NAME ? token_text(c->syntax, token) : reflected_name(c, id);
        if (!name && before != c->syntax->error_count) {
            continue;
        }
        if (!name) {
            check_error(
                c, id,
                record->derived
                    ? "a field is named by a name, or by the `name` of a type's field or variant"
                    : "expected a name");
            continue;
        }
        if (id->kind == N_NAME && !check_name(c->syntax, token, name)) {
            continue;
        }
        const Member *old = !expansion.selected ? NULL
                            : variant           ? variant_field(record, variant, name)
                                                : member_of(type, name);
        if (old) {
            if (record->derived) {
                diagnose(
                    c->syntax,
                    (Problem){.span = span_of(id),
                              .text = combine(c->arena, "the field `", name, "` is declared twice"),
                              .note_file = &c->syntax->file,
                              .note_span = span_of(required(old->declaration, R_NAME)),
                              .note = "declared here"});
            } else {
                redeclared(c->syntax, token, name, old->at);
            }
            continue;
        }
        if (variant && tag_of(d, R_VISIBILITY) != V_PRIVATE) {
            check_error(c, d,
                        "a variant's fields are seen wherever its enum is, and take no `pub`");
        }
        c->exposure = variant ? visibility : exposed_by(c->module, d, visibility);
        c->field = required(d, R_TY);
        if (!expansion.selected) {
            set_field_type(c, record, NULL, read_type(c, c->field));
            continue;
        }
        const size_t i = record->count++;
        Member *member = &record->members[i];
        *member =
            (Member){.name = name, .at = token, .declaration = d, .index = i, .variant = variant};
        if (record->derived) {
            set_field_type(c, record, member, read_type(c, c->field));
        } else {
            FieldRequest *request = NEW(c->arena, FieldRequest, 1);
            *request = (FieldRequest){
                .needed = field_layouts(c), .member = member, .exposure = c->exposure};
            *declaration->tail = request;
            declaration->tail = &request->next;
        }
        const Node *fallback = child(d, R_DEFAULT);
        if (variant) {
            ++variant->count;
            if (fallback) {
                check_error(c, fallback,
                            "a variant's field takes no default: a struct's alone does");
            }
        } else if (fallback && !record->derived) {
            if (!declared) {
                const char *field = combine(c->arena, record->item->name, ".", name);
                declared = constant_definition(c, d, token, field);
            }
            member->fallback = declared;
        }
    }
    if (record->derived && record->holds_ref) {
        derived_regions(c->arena, type, record, first);
    }
    if (record->count != expected) {
        record->invalid_fields = true;
    }
}
static void check_layout_fields(Checker *c, const Record *record) {
    if (record->c_layout && !record->invalid_fields) {
        for (size_t i = 0; i < record->count; ++i) {
            const Member *field = &record->members[i];
            const Type field_type = field->type;
            if (field_type.kind != UNKNOWN && !c_field(field_type)) {
                check_error(
                    c, required(field->declaration, R_TY),
                    "a field of a `@layout(c)` struct is a number, `bool`, a raw pointer to a "
                    "type with a size, an `extern fn`, an `Option` of one, an array of them or "
                    "a `@layout(c)` struct");
            }
        }
    }
}
static void uses_layout(Generics g, Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        if (argument_for(g, parameter_if_any(type))) {
            g.params[type_parameter(type)->index]->indirect = false;
        }
    } else if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record_of(type)->count; i++) {
            uses_layout(g, record_of(type)->members[i].type);
        }
    } else if (record_if_any(type)) {
        const Generics nested = named_record(type)->generics;
        for (size_t i = 0; i < nested.count; i++) {
            if (!nested.params[i]->indirect) {
                uses_layout(g, nested.args[i].type);
            }
        }
    }
}
// The first declaration that a value of the type holds and that is not read.
static Record *unread_in(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (!record_if_any(type)) {
        return NULL;
    }
    const Record *record = named_record(type);
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record->count; ++i) {
            Record *found = unread_in(record->members[i].type);
            if (found) {
                return found;
            }
        }
        return NULL;
    }
    if (record->item && record->item->value.record->state == UNREAD) {
        return record->item->value.record;
    }
    const Generics g = record->generics;
    for (size_t i = 0; i < g.count; ++i) {
        Record *found = g.params[i]->indirect ? NULL : unread_in(g.args[i].type);
        if (found) {
            return found;
        }
    }
    return NULL;
}
// A struct or an enum that a value of the field's type holds.
typedef struct Held Held;
struct Held {
    Member *field;
    Record *record;
    Held *next;
};
typedef struct Nesting Nesting;
struct Nesting {
    Nesting *outer;
    Record *record;
    Held *held;
};
static Held **held_by_value(Arena *arena, Member *field, Type type, Held **tail) {
    while (type.kind == ARRAY_TYPE || (type.kind == UNKNOWN && type.data.element)) {
        type = type.kind == ARRAY_TYPE ? *element_of(type) : *type.data.element;
    }
    if (!record_if_any(type)) {
        return tail;
    }
    const Record *record = named_record(type);
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record->count; ++i) {
            tail = held_by_value(arena, field, record->members[i].type, tail);
        }
        return tail;
    }
    if (record->item) {
        *tail = NEW(arena, Held, 1);
        **tail = (Held){.field = field, .record = record->item->value.record};
        tail = &(*tail)->next;
    }
    const Generics g = record->generics;
    for (size_t i = 0; i < g.count; ++i) {
        if (!g.params[i]->indirect) {
            tail = held_by_value(arena, field, g.args[i].type, tail);
        }
    }
    return tail;
}
// The first declaration that a value of the type holds, however deep, and that `wanted` says is it.
static Record *first_held(Arena *arena, Type type, bool (*wanted)(const void *, const Record *),
                          const void *by) {
    Held *all = NULL;
    Held **tail = held_by_value(arena, NULL, type, &all);
    for (const Held *one = all; one; one = one->next) {
        if (wanted(by, one->record)) {
            return one->record;
        }
        for (size_t i = 0; i < one->record->count; ++i) {
            // Each once, as those that hold themselves are told of later.
            Held *more = NULL;
            held_by_value(arena, NULL, one->record->members[i].type, &more);
            for (Held *next = NULL; more; more = next) {
                next = more->next;
                more->next = NULL;
                const Held *seen = all;
                while (seen && seen->record != more->record) {
                    seen = seen->next;
                }
                if (!seen) {
                    *tail = more;
                    tail = &more->next;
                }
            }
        }
    }
    return NULL;
}
static bool is_record(const void *wanted, const Record *record) {
    return wanted == record;
}
bool holds_by_value(Arena *arena, Type type, const Record *held) {
    return first_held(arena, type, is_record, held) != NULL;
}
static bool is_awaiting(const void *checked, const Record *record) {
    return awaits_value(checked, record);
}
// Tells of the value being computed that needs a value of the type, where a declaration that one
// holds waits on it.
static void need_held(Checker *c, Type type) {
    // What holds a value of a wrong type is wrong by that alone.
    Record *waiting = c->checked->computing && type.kind != UNKNOWN
                          ? first_held(c->arena, type, is_awaiting, c->checked)
                          : NULL;
    if (!waiting) {
        return;
    }
    Record *reading = c->checked->reading;
    if (field_cycle(c->checked, waiting, reading ? record_type(reading) : type) && c->function) {
        c->function->invalid = true;
    }
}
void read_held(Checker *c, Type type) {
    for (const Record *next = unread_in(type); next; next = unread_in(type)) {
        (void)declared_type(c, next->item);
    }
    need_held(c, type);
}
static Nesting *nest(Arena *arena, Record *record, Nesting *outer) {
    // Of one whose fields are not all read no circle is known.
    if (record->invalid_fields) {
        record->nesting = NESTED;
        return outer;
    }
    record->nesting = OPEN_NEST;
    Nesting *top = NEW(arena, Nesting, 1);
    *top = (Nesting){.outer = outer, .record = record};
    Held **tail = &top->held;
    // Those a `comptime` block writes are held as they are written.
    Member *members = record->derived ? record->derived->members : record->members;
    const size_t count = record->derived ? record->derived->count : record->count;
    for (size_t i = 0; i < count; ++i) {
        tail = held_by_value(arena, &members[i], members[i].type, tail);
    }
    return top;
}
void refuse_circles(Checker *c, Record *record) {
    Nesting *top = record->nesting == UNSEEN_NEST ? nest(c->arena, record, NULL) : NULL;
    while (top) {
        const Held *held = top->held;
        if (!held) {
            top->record->nesting = NESTED;
            top = top->outer;
            continue;
        }
        top->held = held->next;
        if (held->record->nesting == UNSEEN_NEST) {
            top = nest(c->arena, held->record, top);
        } else if (held->record->nesting == OPEN_NEST) {
            diagnose(top->record->item->module->syntax,
                     (Problem){.span = span_of(required(held->field->declaration, R_TY)),
                               .text = combine(c->arena, "this field makes `",
                                               held->record->item->name, "` hold itself")});
            // It holds nothing more, and nothing lays out what has no end.
            held->field->type = unknown_type();
            top->record->incomplete = true;
        }
    }
}
// A field can name a callback whose C layout is declared later, including in another module.
void begin_record(Checker *c, Item *item) {
    Record *record = item->value.record;
    const Node *n = item->node;
    ++c->checked->declared_records;
    record->generics = parameters(c, (Generics){0}, n);
    record->name = instance_name(c->arena, item->name, record->generics);
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        switch (marker_kind(c->syntax, a)) {
        case MARK_LAYOUT: {
            const Node *arg = child(required(a, R_VALUE), R_ARGS);
            if (n->kind != N_STRUCT) {
                break;
            }
            if (!arg || arg->next || arg->kind != N_NAME ||
                !equals(spelling(c->syntax, arg->first), "c")) {
                record->invalid_fields = true;
                check_error(c, a, "the one layout a marker names is C's: `@layout(c)`");
            } else {
                record->c_layout = true;
            }
            break;
        }
        case MARK_MUST_CLOSE:
            record->must_close = true;
            break;
        case MARK_NON_EXHAUSTIVE:
            record->non_exhaustive = n->kind == N_ENUM;
            break;
        case MARK_UNKNOWN:
            record->invalid_fields = true;
            break;
        default:
            break;
        }
    }
}
Type record_type(Record *record) {
    return (Type){.kind = record->item->node->kind == N_ENUM ? ENUM_TYPE : STRUCT_TYPE,
                  .name = record->name,
                  .data.record = record,
                  .nested = argument_types(record->generics)};
}
static void start_declaration(Declaration *declaration, Declaration *parent, Checker *c,
                              Record *record) {
    const Item *item = record->item;
    const Node *n = item->node;
    const Type type = record_type(record);
    *declaration = (Declaration){
        .parent = parent, .record = record, .type = type, .tail = &declaration->first};
    record->state = READING;
    record->read_in = c->checked->computing;
    // One that holds itself is told of once all are read, and is asked for its layout before.
    record->layout = (Layout){.alignment = 1};
    Checker *inner = &declaration->checker;
    *inner = (Checker){.arena = c->arena,
                       .checked = c->checked,
                       .generics = record->generics,
                       .layout = record,
                       .module = item->module,
                       .syntax = item->module->syntax};
    const size_t before = inner->syntax->error_count;
    const Tag visibility = exposed_by(inner->module, n, V_EXPORTED);
    declaration->visibility = visibility;
    record->invalid_fields = record->invalid_fields || before != inner->syntax->error_count;
    if (!record->invalid_fields && !inner->module->scope->package->embedded) {
        const Node *members = child(n, n->kind == N_ENUM ? R_VARIANTS : R_MEMBERS);
        for (const Node *part = members; part; part = part->next) {
            check_markers(inner->module, n, part);
        }
    }
    if (n->kind == N_STRUCT && !record->generics.count) {
        for (const Node *d = child(n, R_MEMBERS); d; d = d->next) {
            if (d->kind == N_COMPTIME) {
                check_error(inner, d,
                            "`comptime` in a struct's body asks something of its generic "
                            "parameters, and this one has none");
                record->invalid_fields = true;
                break;
            }
        }
    }
    if (record->invalid_fields) {
        record->layout = (Layout){.alignment = 1};
        record->state = COMPLETE;
        return;
    }
    if (n->kind == N_ENUM) {
        const Node *variants = child(n, R_VARIANTS);
        size_t total = 0;
        for (const Node *v = variants; v; v = v->next) {
            total += node_count(child(v, R_FIELDS));
        }
        if (!variants) {
            diagnose(inner->syntax,
                     (Problem){.span = item->at->span,
                               .text = "an enum has a variant: `Never` is the type with no value, "
                                       "and `struct Tag { }` one that only tells two types apart"});
        }
        record->members = NEW(c->arena, Member, total);
        record->variants = NEW(c->arena, Variant, node_count(variants));
        for (const Node *v = variants; v; v = v->next) {
            if (!member_markers(inner->syntax, v)) {
                record->invalid_fields = true;
                continue;
            }
            const Token *token = token_of(v, R_NAME);
            const Text label = spelling(inner->syntax, token);
            const char *name = copy_text(c->arena, label);
            if (!is_lang(type, implicit_variant(label)) &&
                !check_name(inner->syntax, token, name)) {
                record->invalid_fields = true;
                continue;
            }
            const Variant *old = variant_named(record, name);
            if (old) {
                redeclared(inner->syntax, token, name, old->at);
                record->invalid_fields = true;
                continue;
            }
            const size_t index = record->variant_count++;
            Variant *variant = &record->variants[index];
            *variant = (Variant){.name = name, .at = token, .index = index, .start = record->count};
            read_fields(declaration, variant, child(v, R_FIELDS));
        }
    } else {
        const Node *members = child(n, R_MEMBERS);
        for (const Node *d = members; d; d = d->next) {
            if (d->kind == N_COMPTIME) {
                if (!record->derived) {
                    record->derived = NEW(c->arena, DerivedFields, 1);
                    *record->derived = (DerivedFields){0};
                }
            }
        }
        if (record->derived) {
            record->invalid_fields = !declared_fields(inner, record->derived, members, visibility);
            for (size_t i = 0; i < record->derived->count; ++i) {
                record->holds_ref =
                    record->holds_ref || holds_reference(record->derived->members[i].type);
            }
        } else {
            read_fields(declaration, NULL, members);
        }
    }
}
static void finish_declaration(Declaration *declaration) {
    Checker *c = &declaration->checker;
    Record *record = declaration->record;
    check_layout_fields(c, record);
    if (!record->derived && record->generics.count) {
        for (size_t i = 0; i < record->generics.count; i++) {
            record->generics.params[i]->indirect = true;
        }
        for (size_t i = 0; i < record->count; i++) {
            uses_layout(record->generics, record->members[i].type);
        }
    }
    // One with parameters is laid out where a body asks: to do it here would fill an instance for
    // each of its fields, also where nothing uses it. One too large is told of where a value is
    // held.
    if (record->generics.count) {
        record->unfilled = true;
    } else if (layout_fields(record) == TOO_LARGE && record->size_report == NO_SIZE_REPORT) {
        record->size_report = AT_DECLARATION;
    }
    record->state = COMPLETE;
}
Type declared_type(Checker *c, const Item *item) {
    Record *record = item->value.record;
    const Type type = record_type(record);
    if (c->indirect) {
        return type;
    }
    if (record->state == COMPLETE || record->state == READING) {
        need_held(c, type);
        return type;
    }
    // A chain of declarations is as long as the list of types in the program. A record
    // already on the stack is READING, so no declaration can be pushed twice.
    const ErrorsElsewhere before = errors_elsewhere(c->checked);
    Record *outer = c->checked->reading;
    c->checked->reading = record;
    Declaration first = {0};
    start_declaration(&first, NULL, c, record);
    Declaration *top = &first;
    while (top) {
        FieldRequest *request = top->first;
        if (!request) {
            if (top->record->state == READING) {
                finish_declaration(top);
            }
            top = top->parent;
            continue;
        }
        Checker *inner = &top->checker;
        Record *next = next_layout(top->record, &request->needed);
        inner->exposure = request->exposure;
        inner->field = required(request->member->declaration, R_TY);
        if (!next) {
            if (!request->read) {
                inner->indirect = true;
                request->type = read_type(inner, inner->field);
                inner->indirect = false;
                request->read = true;
            }
            // What stands for a parameter by its default or in a name for a type is in the type
            // alone.
            next = unread_in(request->type);
        }
        if (next) {
            Declaration *nested = NEW(c->arena, Declaration, 1);
            start_declaration(nested, top, c, next);
            top = nested;
            continue;
        }
        need_held(inner, request->type);
        set_field_type(inner, top->record, request->member, request->type);
        top->first = request->next;
    }
    c->checked->reading = outer;
    add_errors_elsewhere(c->checked, before);
    return type;
}
void derived_fields(Record *record) {
    const Item *item = record->item;
    Module *m = item->module;
    const Type type = record_type(record);
    if (depends_on_arguments(type)) {
        return;
    }
    Function *context = NEW(m->syntax->arena, Function, 1);
    *context = (Function){.module = m,
                          .name = type.name,
                          .node = item->node,
                          .package = m->scope->package,
                          .owner = type,
                          .generics = record->generics,
                          .reflecting = true};
    Checker c = {.arena = m->syntax->arena,
                 .checked = m->scope->checked,
                 .syntax = m->syntax,
                 .module = m,
                 .generics = record->generics,
                 .function = context};
    const size_t first = m->syntax->problem_count;
    const size_t errors = m->syntax->error_count;
    Declaration declaration = {.checker = c,
                               .record = record,
                               .type = type,
                               .visibility = tag_of(item->node, R_VISIBILITY)};
    read_fields(&declaration, NULL, child(item->node, R_MEMBERS));
    check_layout_fields(&c, record);
    note_instance(context, first);
    if (errors != m->syntax->error_count) {
        record->invalid_fields = true;
    }
}
