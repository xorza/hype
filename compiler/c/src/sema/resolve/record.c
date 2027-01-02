#include "record.h"
#include "base/arena.h"
#include "branches.h"
#include "checker.h"
#include "circle.h"
#include "constant.h"
#include "declare.h"
#include "generics.h"
#include "lang.h"
#include "marker_kind.h"
#include "named_values.h"
#include "on_demand.h"
#include "reflection.h"
#include "refusals.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/notes.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/regions.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type_read.h"
#include "warnings.h"
#include <assert.h>

static bool names_format(Type type) {
    if (is_lang(type, LI_FMT)) {
        return true;
    }
    if (has_signature(type) || type.kind == DYN_TYPE) {
        return false;
    }
    for (size_t i = 0; i < part_count(type); ++i) {
        if (names_format(type_part(type, i))) {
            return true;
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
typedef struct PendingField PendingField;
struct PendingField {
    Member *member;
    ValueRef *references;
    PendingField *next;
};
static Type field_type(Checker *c, Member *member) {
    if (!c->layout) {
        return read_type(c, c->field);
    }
    NamesInType names = {0};
    const Type type = declared_as(c, c->field, read_type, &names);
    if (names.first) {
        PendingField *request = NEW(c->arena, PendingField, 1);
        *request =
            (PendingField){.member = member, .references = names.first, .next = c->layout->pending};
        c->layout->pending = request;
    }
    return type;
}
// Reads the field that `d` writes, of `of`. Whether it is one: what is wrong with its type alone
// leaves it there.
static bool declared_field(Checker *c, DerivedFields *fields, const Node *of, const Node *d,
                           Tag visibility) {
    assert(d->kind == N_FIELD_DECL);
    if (c->module->scope->package->role != ROLE_EMBEDDED) {
        check_markers(c->module, of, d);
    }
    if (!member_markers(c->syntax, d)) {
        return false;
    }
    const Node *fallback = child(d, R_DEFAULT);
    if (fallback) {
        check_error(c, fallback,
                    "a field takes no default in a struct whose fields a `comptime` block writes");
        return false;
    }
    const Node *id = required(d, R_NAME);
    const Node *pieces = id->kind == N_MADE_NAME ? child(id, R_PIECES) : NULL;
    for (const Node *piece = pieces; piece; piece = piece->next) {
        if (piece->kind != N_NAME_TEXT && !piece_name(c, piece)) {
            return false;
        }
    }
    if (id->kind != N_NAME && id->kind != N_FIELD && id->kind != N_MADE_NAME) {
        no_field_name(c, id);
        return false;
    }
    const char *name = token_text(c->syntax, id->first);
    if (id->kind == N_NAME && !check_name(c->syntax, id->first, name)) {
        return false;
    }
    c->exposure = exposed_by(c->module, d, visibility);
    c->field = required(d, R_TY);
    const Type type = field_type(c, &fields->members[fields->count]);
    const size_t i = fields->count++;
    fields->members[i] =
        (Member){.name = name, .type = type, .at = id->first, .declaration = d, .index = i};
    return true;
}
// Gives whether what they are is known.
static bool declared_fields(Checker *c, DerivedFields *fields, const Node *of, Tag visibility) {
    const UnrolledList all = expand_list(c, child(of, R_MEMBERS), R_MEMBERS);
    size_t count = 0;
    for (Expansion it = all.first; it.node; advance(&it)) {
        ++count;
    }
    fields->members = NEW(c->arena, Member, count);
    bool are_right = all.is_whole;
    ListCursor cursor = items_of(c, &all);
    while (next_item(c, &cursor)) {
        are_right = declared_field(c, fields, of, cursor.item.node, visibility) && are_right;
    }
    return are_right;
}
typedef struct {
    Record *record;
    Type type;
    Checker checker;
    Tag visibility;
} Declaration;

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
// Reads the field that `it`, which the checker is at, declares, whose default is `fallback`.
// Whether it is one: what is wrong with its type alone leaves it there, but in one type of a struct
// with a `comptime` block.
static bool read_field(Declaration *declaration, Variant *variant, Expansion it,
                       Constant *fallback) {
    Checker *c = &declaration->checker;
    Record *record = declaration->record;
    const Node *d = it.node;
    if (variant && d->kind != N_FIELD_DECL) {
        check_error(c, d,
                    "a variant's fields are written out: a struct's are what a `comptime if` "
                    "or a `comptime for` gives");
        return false;
    }
    assert(d->kind == N_FIELD_DECL);
    if (!member_markers(c->syntax, d)) {
        return false;
    }
    const Node *id = required(d, R_NAME);
    const Token *token = id->first;
    const size_t before = c->syntax->problems.error_count;
    const char *name = NULL;
    if (id->kind == N_NAME) {
        name = token_text(c->syntax, token);
    } else if (id->kind != N_MADE_NAME) {
        name = reflected_name(c, id);
    } else if (record->derived) {
        name = made_name(c, id);
    }
    if (!name) {
        if (before == c->syntax->problems.error_count && record->derived) {
            no_field_name(c, id);
        } else if (before == c->syntax->problems.error_count) {
            check_error(c, id, "expected a name");
        }
        return false;
    }
    if (id->kind == N_NAME && !check_name(c->syntax, token, name)) {
        return false;
    }
    const Member *old = !it.selected ? NULL
                        : variant    ? variant_field(record, variant, name)
                                     : struct_field(declaration->record, name);
    if (old) {
        if (record->derived) {
            diagnose(c->syntax,
                     with_note(c->syntax->arena,
                               (Problem){.span = span_of(id),
                                         .text = COMBINE(c->arena, "the field `", name,
                                                         "` is declared twice")},
                               note_at(c->syntax, span_of(required(old->declaration, R_NAME)),
                                       "the first is here")));
        } else {
            redeclared(c->syntax, token, name, old->at);
        }
        return false;
    }
    if (variant && tag_of(d, R_VISIBILITY) != V_PRIVATE) {
        check_error(c, d, "a variant's fields are seen wherever its enum is, and take no `pub`");
    }
    c->exposure =
        variant ? declaration->visibility : exposed_by(c->module, d, declaration->visibility);
    c->field = required(d, R_TY);
    if (!it.selected) {
        set_field_type(c, record, NULL, read_type(c, c->field));
        return true;
    }
    const size_t i = record->count++;
    Member *member = &record->members[i];
    *member = (Member){.name = name, .at = token, .declaration = d, .index = i, .variant = variant};
    set_field_type(c, record, member, field_type(c, member));
    const Node *given = child(d, R_DEFAULT);
    if (variant) {
        ++variant->count;
        if (given) {
            check_error(c, given, "a variant's field takes no default: a struct's alone does");
        }
    } else if (given && !record->derived) {
        if (!fallback) {
            const char *field = COMBINE(c->arena, record->item->name, ".", name);
            fallback = constant_definition(c, d, token, field);
        }
        member->fallback = fallback;
    }
    return !record->derived || member->type.kind != UNKNOWN;
}
static void read_fields(Declaration *declaration, Variant *variant, const Node *members) {
    Checker *c = &declaration->checker;
    Record *record = declaration->record;
    const UnrolledList list =
        variant ? (UnrolledList){.first = {.node = members, .selected = true, .original = true},
                                 .is_whole = true}
                : expand_list(c, members, R_MEMBERS);
    if (!variant) {
        size_t count = 0;
        for (Expansion it = list.first; it.node; advance(&it)) {
            count += it.selected;
        }
        record->members = NEW(c->arena, Member, count);
    }
    bool are_right = list.is_whole;
    const Item *pending = record->defaults;
    ListCursor cursor = items_of(c, &list);
    while (next_item(c, &cursor)) {
        Constant *fallback = NULL;
        if (pending && pending->node == cursor.item.node) {
            fallback = pending->value.constant;
            pending = pending->next;
        }
        are_right = read_field(declaration, variant, cursor.item, fallback) && are_right;
    }
    if (record->derived && record->holds_ref) {
        derived_regions(c->arena, declaration->type, record, list.first);
    }
    record->invalid_fields = record->invalid_fields || !are_right;
}
static void check_layout_fields(Checker *c, const Record *record) {
    if (record->c_layout && !record->invalid_fields) {
        for (size_t i = 0; i < record->count; ++i) {
            const Member *field = &record->members[i];
            const Type field_type = right_whole(field->type);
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
        if (g.params[i]->by_value) {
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
static bool holds_argument(Type type, const Parameter *p) {
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        const Parameter *held = type_parameter(type);
        return (held->reflected ? held->reflected->owner : held) == p;
    }
    const Record *record = record_if_any(type) ? type.data.record : NULL;
    if (!record) {
        return false;
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < record->count; ++i) {
            if (holds_argument(record->members[i].type, p)) {
                return true;
            }
        }
        return false;
    }
    const Generics g = record->generics;
    for (size_t i = 0; i < g.count; ++i) {
        if (g.params[i]->by_value && holds_argument(g.args[i].type, p)) {
            return true;
        }
    }
    return false;
}
// Whether a field of `declared` that is not wrong holds the argument of `p`, which `by_value` says
// of the fields as they are written.
static bool still_holds(const Record *declared, const Parameter *p) {
    bool wrong = false;
    for (size_t i = 0; i < declared->count; ++i) {
        wrong = wrong || declared->members[i].type.kind == UNKNOWN;
    }
    if (!wrong) {
        return true;
    }
    for (size_t i = 0; i < declared->count; ++i) {
        if (holds_argument(declared->members[i].type, p)) {
            return true;
        }
    }
    return false;
}
static void order_layout(Checker *c, Record *record, Record **records, size_t *count) {
    Nesting *top = record->nesting == UNSEEN_NEST ? nest(c->arena, record, NULL) : NULL;
    while (top) {
        const Held *held = top->held;
        if (!held) {
            top->record->nesting = NESTED;
            assert(*count < c->checked->declared_records);
            records[(*count)++] = top->record;
            top = top->outer;
            continue;
        }
        top->held = held->next;
        if (held->record->nesting == UNSEEN_NEST) {
            top = nest(c->arena, held->record, top);
        } else if (held->record->nesting == OPEN_NEST &&
                   (held->field->type.kind != UNKNOWN || held->field->type.data.element)) {
            diagnose(top->record->item->module->syntax,
                     (Problem){.span = span_of(required(held->field->declaration, R_TY)),
                               .text = COMBINE(c->arena, "this field makes `",
                                               held->record->item->name, "` hold itself")});
            // It holds nothing more, and nothing lays out what has no end.
            held->field->type = unknown_type();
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
            const Node *arg = child_if_any(required(a, R_VALUE), R_ARGS);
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
        case MARK_MUST_READ:
            record->must_read = true;
            break;
        case MARK_SEALED:
            record->sealed = n->kind == N_STRUCT;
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
static Type record_type(Record *record) {
    return (Type){.kind = record->item->node->kind == N_ENUM ? ENUM_TYPE : STRUCT_TYPE,
                  .name = record->name,
                  .data.record = record,
                  .nested = argument_types(record->generics)};
}
void declare_fields(Checker *c, Record *record) {
    const Item *item = record->item;
    const Node *n = item->node;
    const Type type = record_type(record);
    Declaration own = {.record = record, .type = type};
    Declaration *declaration = &own;
    record->state = READING;
    record->read_in = c->checked->computing;
    // One that holds itself is told of once all are read, and is asked for its layout before.
    record->layout = (Layout){.alignment = 1};
    Checker *inner = &declaration->checker;
    *inner = (Checker){.arena = c->arena,
                       .checked = c->checked,
                       .generics = record->generics,
                       .layout = record,
                       .indirect = true,
                       .module = item->module,
                       .syntax = item->module->syntax};
    const size_t before = inner->syntax->problems.error_count;
    const Tag visibility = exposed_by(inner->module, n, V_EXPORTED);
    declaration->visibility = visibility;
    record->invalid_fields =
        record->invalid_fields || before != inner->syntax->problems.error_count;
    for (const Node *d = n->kind == N_STRUCT ? child(n, R_MEMBERS) : NULL; d; d = d->next) {
        if (d->kind == N_COMPTIME && !record->derived) {
            record->derived = NEW(c->arena, DerivedFields, 1);
            *record->derived = (DerivedFields){0};
        }
    }
    if (n->kind == N_ENUM && !child(n, R_VARIANTS)) {
        diagnose(inner->syntax,
                 (Problem){.span = item->at->span,
                           .text = "an enum has a variant: `Never` is the type with no value, "
                                   "and `struct Tag { }` one that only tells two types apart"});
        record->invalid_fields = true;
    }
    if (!record->invalid_fields && !record->derived &&
        inner->module->scope->package->role != ROLE_EMBEDDED) {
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
        record->incomplete = true;
        record->state = COMPLETE;
        return;
    }
    if (n->kind == N_ENUM) {
        const Node *variants = child(n, R_VARIANTS);
        size_t total = 0;
        for (const Node *v = variants; v; v = v->next) {
            total += node_count(child(v, R_FIELDS));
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
        if (record->derived) {
            if (!declared_fields(inner, record->derived, n, visibility)) {
                record->invalid_fields = true;
            }
            for (size_t i = 0; i < record->derived->count; ++i) {
                record->holds_ref =
                    record->holds_ref || holds_reference(record->derived->members[i].type);
            }
        } else {
            read_fields(declaration, NULL, child(n, R_MEMBERS));
        }
    }
    PendingField *fields = record->pending;
    record->pending = NULL;
    while (fields) {
        PendingField *next = fields->next;
        fields->next = record->pending;
        record->pending = fields;
        fields = next;
    }
    // It is in no order of layouts, so nothing may ever lay it out.
    record->incomplete = record->invalid_fields;
    record->state = DECLARED;
}

static Checker checking(Checker *c, Record *record) {
    Module *module = record->item->module;
    return (Checker){.arena = c->arena,
                     .checked = c->checked,
                     .layout = record,
                     .generics = record->generics,
                     .module = module,
                     .syntax = module->syntax};
}

static void finish_declaration(Checker *c, Record *record) {
    Checker inner = checking(c, record);
    for (size_t i = 0; i < record->count; i++) {
        if (holds_error(record->members[i].type, 0)) {
            record->incomplete = true;
        }
    }
    check_layout_fields(&inner, record);
    if (record->generics.count) {
        record->unfilled = true;
    } else if (layout_fields(record) == TOO_LARGE && record->size_report == NO_SIZE_REPORT) {
        record->size_report = AT_DECLARATION;
    }
    record->state = COMPLETE;
    record->read_in = NULL;
}
static bool is_declaration(const Record *record) {
    return record->item && record->item->value.record == record;
}
void settle_fields(Checker *c, Record *record) {
    if (!record->pending) {
        return;
    }
    Checker inner = checking(c, record);
    for (const PendingField *field = record->pending; field; field = field->next) {
        inner.field = required(field->member->declaration, R_TY);
        field->member->type = with_values(&inner, field->references, field->member->type);
    }
    record->pending = NULL;
}
static bool start_layout(Checker *c, Record *record) {
    if (record->state == READING) {
        return false;
    }
    if (record->state == LAYING_OUT) {
        if (c->checked->computing && awaits_value(c->checked, record) &&
            field_cycle(c->checked, record) && c->function) {
            c->function->invalid = true;
        }
        return false;
    }
    if (is_declaration(record)) {
        if (record->state == UNREAD) {
            declare_fields(c, record);
        }
        settle_fields(c, record);
        if (record->state != DECLARED) {
            return false;
        }
    } else {
        if (record->item) {
            // Before it is being laid out: a value that they name and that needs it goes through
            // all of it.
            settle_fields(c, record->item->value.record);
        }
        if (!record->unfilled || record->incomplete) {
            return false;
        }
    }
    record->state = LAYING_OUT;
    record->read_in = c->checked->computing;
    return true;
}
typedef struct Filling Filling;
struct Filling {
    Filling *outer;
    Record *record;
    size_t at;
};
static Record *held_record(Type type) {
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        type = *element_of(type);
    }
    return record_if_any(type) ? type.data.record : NULL;
}
static Record *next_record(Filling *top) {
    Record *r = top->record;
    if (r->item && !is_declaration(r)) {
        if (!top->at) {
            ++top->at;
            return r->item->value.record;
        }
        Generics args = r->generics;
        while (top->at <= args.count) {
            const size_t i = top->at++ - 1;
            if (args.params[i]->by_value && still_holds(r->item->value.record, args.params[i])) {
                Record *inner = held_record(args.args[i].type);
                if (inner) {
                    return inner;
                }
            }
        }
        return NULL;
    }
    while (top->at < r->count) {
        const Type field = r->members[top->at++].type;
        Record *inner = held_record(field);
        if (inner) {
            return inner;
        }
    }
    return NULL;
}
void read_held(Checker *c, Type type) {
    if (!has_read(c->checked, NAMES_READ)) {
        return;
    }
    Record *record = held_record(type);
    if (!record || (is_declaration(record) && record->state == COMPLETE)) {
        return;
    }
    const ErrorsElsewhere before = errors_elsewhere(c->checked);
    Filling first = {.record = record};
    Filling *top = start_layout(c, record) ? &first : NULL;
    while (top) {
        Record *next = next_record(top);
        if (next) {
            if (start_layout(c, next)) {
                Filling *nested = NEW(c->arena, Filling, 1);
                *nested = (Filling){.outer = top, .record = next};
                top = nested;
            }
            continue;
        }
        Record *r = top->record;
        if (is_declaration(r)) {
            finish_declaration(c, r);
        } else {
            r->state = r->item ? UNREAD : COMPLETE;
            r->read_in = NULL;
        }
        top = top->outer;
    }
    add_errors_elsewhere(c->checked, before);
}
Type declared_type(Checker *c, const Item *item) {
    const Type type = record_type(item->value.record);
    if (!c->indirect) {
        read_held(c, type);
    }
    return type;
}
Type item_type(const Item *item) {
    Module *m = item->module;
    Checker c = {
        .checked = m->scope->checked, .arena = m->syntax->arena, .module = m, .syntax = m->syntax};
    return declared_type(&c, item);
}
LayoutOrder order_layouts(Checker *c) {
    LayoutOrder order = {.items = (Record **)NEW(c->arena, Record *, c->checked->declared_records)};
    for (const Package *p = c->checked->program->first; p; p = p->following) {
        for (const Module *m = p->modules; m; m = m->next) {
            for (const Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
                    order_layout(c, item->value.record, order.items, &order.count);
                }
            }
        }
    }
    // Each after those it holds, by which it may hold an argument no more.
    for (size_t i = 0; i < order.count; ++i) {
        const Generics g = order.items[i]->generics;
        for (size_t j = 0; j < g.count; ++j) {
            g.params[j]->by_value =
                g.params[j]->by_value && still_holds(order.items[i], g.params[j]);
        }
    }
    return order;
}

void derived_fields(Record *record) {
    const Item *item = record->item;
    Module *m = item->module;
    const Type type = record_type(record);
    if (record->invalid_fields || depends_on_arguments(type)) {
        return;
    }
    for (size_t i = 0; i < record->derived->count; ++i) {
        if (record->derived->members[i].type.kind == UNKNOWN) {
            record->invalid_fields = true;
            return;
        }
    }
    Function *context = NEW(m->syntax->arena, Function, 1);
    *context = (Function){.module = m,
                          .name = type.name,
                          .node = item->node,
                          .package = m->scope->package,
                          .owner = type,
                          .generics = record->generics,
                          .reflecting = true};
    BodyCheck state = {0};
    Checker c = {.arena = m->syntax->arena,
                 .checked = m->scope->checked,
                 .syntax = m->syntax,
                 .module = m,
                 .generics = record->generics,
                 .function = context,
                 .body = &state};
    const size_t first = m->syntax->problems.count;
    Declaration declaration = {.checker = c,
                               .record = record,
                               .type = type,
                               .visibility = tag_of(item->node, R_VISIBILITY)};
    read_fields(&declaration, NULL, child(item->node, R_MEMBERS));
    check_layout_fields(&c, record);
    note_instance(context, first);
}
