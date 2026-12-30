#pragma once
#include "sema/resolve/scope.h"

typedef struct BlockNames BlockNames;
typedef struct LoopFrame LoopFrame;
// A call whose arguments are being checked: what its function gives, with the arguments that its
// parameters stand for, and what the place that it is written in takes.
typedef struct {
    Generics args;
    Type result, want;
    // Whether the type stated where it stands is wrong, which leaves its arguments unstated.
    bool wrong_place;
} Called;
// An effect that a call being checked uses.
typedef struct Asked Asked;
struct Asked {
    const Trait *effect;
    // What is called, and what runs: of a type that is known, a trait's function is the impl's.
    const Function *callee, *runs;
    // Whether the effect's name stands before the dot, and whether the code may use the effect.
    // What is reported of one that it may not is all that is said.
    bool said, allowed;
    const Asked *before;
};
// What the check of one body and of the closures in it keeps until each type in it is known. Every
// list has the last first.
typedef struct {
    Variable *variables;
    Inferred *inferred;
    struct Obligation *obligations;
    struct Matched *matched;
    // The names whose types nothing before their first use states, each an error.
    struct OpenName *open_names;
    // The parameters of the closures of the statements being checked: what stands beside a closure
    // may state the types of its own.
    struct OpenName *open_params;
    // The turns of the `comptime for` loops so far.
    size_t turn_count;
} BodyCheck;
typedef struct {
    Checked *checked;
    Arena *arena;
    Function *function;
    // `NULL` where no body is checked, as in a signature.
    BodyCheck *body;
    Generics generics;
    Syntax *syntax;
    Binding *bindings, *history;
    const BlockNames *names;
    LoopFrame *frame;
    Module *module;
    const Turn *turn;
    size_t type_depth, variant_patterns;
    const Node *field, *picking;
    Record *layout;
    bool invalid_hint;
    // The argument whose type a wrong place of the call's result may have stated.
    const Node *unstated_arg;
    const Node *boxed_arg;
    Type boxed_fn;
    // The call whose value the function returns.
    const Node *returned_call;
    const Called *called;
    // The last first, and those of the innermost call before the others'.
    const Asked *asked;
    Tag exposure;
    bool indirect;
    // A header of an `impl` or a bound.
    bool reading_header;
    // In an `impl` whose type or trait is wrong, where `Self` says nothing.
    bool impl_unread;
    // Of the type being read, where it is one that is kept.
    KeptNames *kept;
    struct NamesInType *collect;
    bool in_unsafe;
} Checker;

// The last three are of a place whose type is told of as wrong, or that is not known: nothing holds
// the value to one. As the value is still given there, or returned, one not copyable is told of.
typedef enum {
    GIVEN,
    PLACE,
    RETURNED,
    DISCARD,
    INVALID_HINT,
    INVALID_GIVEN,
    INVALID_RETURNED
} Expect;
static inline bool invalid_place(Expect expect) {
    return expect >= INVALID_HINT;
}

bool c_field(Type type);
void external_type(Checker *c, const Node *at, Type type);
typedef enum { WRITTEN_FIELD, IMPLICIT_FIELD } FieldAccess;
bool check_field_visibility(Checker *c, Type type, const Member *field, Span at,
                            FieldAccess access);
void check_error(Checker *c, const Node *n, const char *message);
Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first);
// The block of statements that gives no value.
Expr *statements(Checker *c, const Node *n, Expr *first);
size_t node_count(const Node *nodes);
Binding *bind_name(Checker *c, const Token *at, Type type);
// Has the name at `at` stand for `constant` from here on. The body holds no binding for it.
Binding *bind_constant(Checker *c, const Token *at, Constant *constant);
void warn_unread_results(Checker *c);
Binding *bind_local(Checker *c, const Node *pat, Type type);
bool destructures(Checker *c, const Node *pattern);
bool partial_pattern(Checker *c, const Node *pat);
// Tells of what gives no value and stands in no braces after an `else`.
void bare_exit(Checker *c, const Node *n);
Expr *pattern_subject(Checker *c, Expr *value);
// `NULL` for the name of a constant, which is told and binds nothing.
Binding *pattern_binding(Checker *c, const Node *n, Type type);
Expr *check_pattern(Checker *c, const Node *pat, Type type, const Binding *outer);
// Tells of each part of `value` that `pattern` binds and that is not copied out of a place.
void check_parts(Checker *c, const Expr *pattern, const Expr *value);
// Whether `pattern` lends a part of `value` as `&mut`, which is told of where a `&` leads to it.
bool lends_part(Checker *c, const Expr *pattern, Expr *value);
Expr *let_pattern(Checker *c, const Node *n, const Node *pat, Expr *value, Type type);
Expr *builtin_expr(Checker *c, const Node *n, Builtin op, Type result, Expr *value);
Expr *check_string(Checker *c, const Node *n, Type want);
Lang range_kind(const Node *n);
Expr *range_value(Checker *c, const Node *n, Type want);
Expr *for_loop(Checker *c, const Node *n);
Expr *match_arm(Checker *c, const Node *n, Expr *pat, Expr *value);
Expr *match_expr(Checker *c, const Node *n, Type want, Expect expect);
Type result_type(const Checker *c);
bool told_result(const Checker *c);
Type success_type(Type result);
Expr *convert_error(Checker *c, const Node *n, Type expected, Expr *held);
// `e` as a value of `want`, as what is taken in the place of one is made it, or as it is.
Expr *coerce(Checker *c, const Node *n, Expr *e, Type want);
// How `e` is written for a place of the type `want`, an `Option` or a `Result` that holds such a
// value, as `` `Some(x)` ``: NULL where it would not fit so either.
const char *wrapped_text(Checker *c, const Node *n, Expr *e, Type want);
// The name of the variant of `result`, an `Option` or a `Result`, that holds a value.
const char *wrapper(Type result);
Expr *checked_conversion(Checker *c, const Node *n, Type to, Expr *value);
// `Some(value)`, or `None` where that is NULL, of an `Option` of a `type`, as what `gives` names
// does.
Expr *option_value(Checker *c, const Node *n, Type type, Expr *value, const char *gives);
Expr *split_fallible(Checker *c, const Node *n);
Expr *make_variant(Checker *c, const Node *n, Type type, size_t which, Expr *value);
Expr *fail_expr(Checker *c, const Node *n);
Expr *check_condition(Checker *c, const Node *n, bool guarded);
// Tells that nothing can read `b`, which a condition binds.
void unread_name(Checker *c, const Binding *b);
Span list_span(const Node *items);
void record_match(Checker *c, Expr *expr);
// Whether every type in the body is known. One that is not whole has no match taken apart into its
// cases, and is not lowered.
bool check_coverage(Checker *c);
bool expand_patterns(Checker *c, Expr *arm, size_t arity);
void finish_number(Checker *c, Expr *expr);
void type_mismatch(Checker *c, const Node *n, Type want, Type actual);
bool require_type(Checker *c, const Node *n, Type want, Type actual);
void check_discard(Checker *c, const Node *at, Type type);
// What a block or an arm gives: a value, also where the whole may be a place.
Expr *check_tail(Checker *c, const Node *n, Type want, Expect expect);
Expr *check_as(Checker *c, const Node *n, Type want, Expect expect);
bool read_integer(Checker *c, const Node *n, Type type, uint64_t *bits);
typedef struct {
    Type type;
    const Variant *variant;
    const Node *base;
    enum { DECLARED_FIELDS, REFLECTED_FIELDS } fields;
} Constructor;
typedef enum { VALUE_CONSTRUCTOR, PATTERN_CONSTRUCTOR, MARKER_CONSTRUCTOR } Construction;
bool names_variant(Checker *c, const Node *id);
Constructor constructor(Checker *c, const Node *n, Type want, Construction use);
typedef struct {
    // Null where there is none, or none of the name, which is told.
    const Member *field;
    // Whether the module may name it. What it may not is told, and nothing is held to its type.
    bool is_seen;
    // Whether a name stands there, of a field or not.
    bool named;
} NamedField;
NamedField named_field(Checker *c, Constructor ctor, const Node *arg);
bool arguments(Checker *c, const Node *n, size_t arity);
void rest_outside_pattern(Checker *c, const Node *n);
const char *field_name(Checker *c, const Node *n);
const char *declared_name(Type type);
typedef struct {
    // Null where the type has none of the name.
    const Member *member;
    // Whether the module may name it.
    bool is_seen;
} FoundMember;
FoundMember find_member(Checker *c, Type type, const Token *at);
void duplicate_field(Checker *c, Span at, const char *name);
void derived_fields(Record *record);
void begin_record(Checker *c, Item *item);
Type declared_type(Checker *c, const Item *item);
// Reads the declarations that a value of the type holds.
void read_held(Checker *c, Type type);
void declare_fields(Checker *c, Record *record);
// Puts the values that the fields name into their types.
void settle_fields(Checker *c, Record *record);
typedef struct {
    Record **items;
    size_t count;
} LayoutOrder;
LayoutOrder order_layouts(Checker *c);
Type record_type(Record *record);
// Whether a value of `type` holds one of `held`, or is one.
bool holds_by_value(Arena *arena, Type type, const Record *held);
const Parameter *parameter_named(Generics g, const char *name);
Generics parameters(Checker *c, Generics outer, const Node *owner);
bool check_impl_parameters(Checker *c, Generics used);
bool read_generic_value(Checker *c, const Node *n, Type type, Argument *out);
void wrong_generic_count(Checker *c, const Node *at, const char *name, size_t min, size_t max,
                         size_t written);
const char *module_path(Arena *arena, const Module *module);
const char *qualified_module(Arena *arena, const Checked *checked, const Module *module);
const char *qualified_name(Arena *arena, const Checked *checked, const Module *module,
                           const char *identifier);
// What `f` takes and gives, for one that calls it: the body of one that is brought is checked from
// here on.
void signature(Checked *checked, Function *f);
// The function of the library that `lang` marks, for one that calls it: null where none is.
Function *lang_function(Checked *checked, Lang lang);
// The functions of the library that the backend calls, which no source that is checked names.
enum { OF_BACKEND_COUNT = 15 };
extern const Lang of_backend[OF_BACKEND_COUNT];
// As `signature`, for one that calls nothing.
void read_signature(Checked *checked, Function *f);
void missing_body(Syntax *syntax, const Node *n);
void check_body(Checked *checked, Function *f);
void finish_body(Checked *checked, Function *f);
void check_bodies(Checked *checked, Function *first);
void refuse_unsized(Checker *c, const Node *at, Type type);
void refuse_generic(Checker *c, const Node *at, Type type);
void check_element(Checker *c, const Node *at, Type type);
bool accepts_argument(Checker *c, const Node *at, const char *name, const Parameter *p, Type type);
// Whether the arguments of a value of `type` are ones its item takes, each of them asked.
bool read_argument(Checker *c, const Node *n, const char *name, const Parameter *p, Argument *out);
bool accepts_arguments(Checker *c, const Node *at, Type type);
void check_argument_uses(Checker *c);
// Those whose types name a value, once each is in its place.
void settle_argument_uses(Checker *c);
#define TYPES_OF_VALUE                                                                             \
    "a value takes no types in `< >`: a comparison before a comma stands in parentheses, as `(a "  \
    "< b)`"
bool read_arguments(Checker *c, const Node *at, const char *name, Generics args, size_t first,
                    size_t count);
// Whether a value parameter of `g` is of no type that one has, which is told of.
bool wrong_value_type(Generics g);
// The argument that the literal `e` is, a number or a text.
Argument literal_argument(Checker *c, const Expr *e);
// What tells that a value parameter of `type` takes no value such as the one written.
const char *expected_value(Arena *arena, Type type);
bool taken_in_header(Checker *c, const Node *at, Type type, KeptNames names);
// Whether the kept type that `c` read for a header names what is read later, and waits for who asks
// then. One that is wrong otherwise, by the errors since `errors_before`, waits for no value.
bool unread(const Checker *c, size_t errors_before);
Type default_type(Checker *c, const Item *item, Parameter *p);
Type infer_instance(Checker *c, const Node *base, Record *master);
Type read_instance(Checker *c, const Item *item, const Node *site);
bool complete_arguments(Checker *c, const Node *n, Generics args);
Type read_array(Checker *c, const Node *n);
Expr *array_literal(Checker *c, const Node *n, Type want, Expect expect);
// Whether `n` names a binding or a generic parameter, where one of a type is told of as a value.
bool stands_for_value(const Checker *c, const Node *n);
Expr *index_expr(Checker *c, const Node *n);
bool builtin_operand(Type type);
void wrong_operand(Checker *c, const Node *n, Type type);
bool text_equality(Checker *c, const Node *n);
Expr *index_trait(Checker *c, const Node *n, Expr *base, const Node *index);
Expr *mutable_index(Checker *c, Expr *call);
// `e`, a reference that is given to a place of the type `want`, as the call of the `View` of what
// it refers to, where what that gives is of the type and it is not itself; else NULL.
Expr *viewed(Checker *c, Expr *e, Type want);
Expr *unary_trait(Checker *c, const Node *n, Expr *arg);
Expr *binary_trait(Checker *c, const Node *n, Expr *left);
Expr *mixed_call(Checker *c, const Node *n, Expr *left, Expr *right);
bool mixed_operator(Checker *c, Tag tag, Type left, Type right);
bool can_unsize(Arena *arena, Type want, Type found);
// Says that a value of `type`, a slice or a `Str`, is only lent.
void lent_alone(Checker *c, const Node *n, Type type);
Type type_expression(Checker *c, const Node *n);
Type read_type(Checker *c, const Node *n);
void collect_functions(Checker *c);
void enqueue(Checked *checked, Function *f);
// The same of one of a generic function, of which a program has so many at most.
void enqueue_instance(Checked *checked, Function *f);
Binding *local_binding(const Checker *c, const char *name);
Function *associated_item(const Checked *checked, Type type, const char *name);
bool accepts_owner(Checker *c, const Token *id, const Function *f, Type owner, Generics g);
Function *method_named(const Checked *checked, Type type, const char *name);
bool has_receiver(const Function *f);
// Whether what names `f` is held to nothing, for what is told of its declaration: a value parameter
// of a wrong type leaves what each call states unknown.
bool held_to_none(const Function *f);
// What the result of `f` depends on: what `from` names, held to the types by `held_sources`, which
// asks the structs whether they hold a reference.
bool named_sources(Checker *c, Function *f);
bool held_sources(Checker *c, Function *f);
void settle_sources(Checked *checked);
bool several_sources(Checker *c, const Function *f);
void check_receiver(Checker *c, Function *f, const Node *param, size_t index);
Expr *borrow(Checker *c, const Node *n, Expr *place, TypeKind kind);
// Tells that the `dyn` that `object` is has no value of its own to give away at `at`.
void dyn_value(Checker *c, const Node *at, Type object);
Expr *deref(Checker *c, const Node *n, Expr *value);
Expr *box_get(Checker *c, const Node *n, Expr *box);
Expr *through_boxes(Checker *c, Expr *value);
// What a field named of `value` is a field of: behind each reference and each `Box`.
Expr *owner_of_fields(Checker *c, Expr *value);
Expr *auto_deref(Checker *c, Expr *value);
Expr *given(Checker *c, Expr *value, Type want, Expect expect);

void name_error(Checker *c, const Token *at, const char *reason);
Expr *check_expr(Checker *c, const Node *n, Type want);
void mismatch(Checker *c, const Node *n, Type want, const char *found);
Expr *infer_expression(Checker *c, const Node *n, Type want, Expect expect);
// Holds what is inferred of an expression to what its place takes, or tells of it.
Expr *hold_to(Checker *c, const Node *n, Expr *e, Type want, Expect expect);

typedef enum { POSITIVE, NEGATIVE } Sign;
Expr *number_literal(Checker *c, const Node *n, Type want, Sign sign);
Expr *number_conversion(Checker *c, const Node *n, const Node *base, Type to, Builtin op);
Builtin builtin_method(Text name);
// Whether `op` is a method that every number of the kind of `type` has.
bool number_method(Builtin op, Type type);

Expr *check_argument(Checker *c, const Node *n, Type type, Expect expect);
Expr *failed_call(Checker *c, const Node *n);
// Checks what is written where no value has a place, which the tree of the body leaves out.
void check_aside(Checker *c, const Node *n, Type want, Expect expect);
Expr *check_call(Checker *c, const Node *n, Type want);

Type tuple_type_name(Checker *c, const Node *n);
Expr *tuple_value(Checker *c, const Node *n, Type want);
bool known_fields(Checker *c, const Node *at, Type type);
Expr *construct(Checker *c, const Node *n, Constructor ctor, Type want);
void self_is_no_struct(Checker *c, const Node *at, Type self);
// The value of a type or of a variant that is written so, or null where it is none.
Expr *constructed_value(Checker *c, const Node *n, Type want);

Expr *binary_expr(Checker *c, const Node *n, Type want);
Expr *unary_expr(Checker *c, const Node *n, Type want, Expect expect);

Expr *check_block(Checker *c, const Node *n, Type want, Expect expect);
Expr *no_value(Checker *c, const Node *n);
Expr *let_statement(Checker *c, const Node *n);
Expr *if_expr(Checker *c, const Node *n, Type want, Expect expect);
Expr *while_loop(Checker *c, const Node *n);
Expr *leave_loop(Checker *c, const Node *n);
Expr *return_expr(Checker *c, const Node *n);
Expr *defer_call(Checker *c, const Node *n);
// What a type given to an attribute makes, or null where none is.
Expr *attribute_value(Checker *c, const Node *n, Type want);

bool c_pointer(Type type);
Checker signature_context(Checked *checked, Function *f);
void function_bounds(Checker *c, Function *f);
