#include "refusals.h"
#include "checker.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

void not_a_type(Checker *c, const Node *n) {
    check_error(c, n, "expected a type");
}
void not_a_value(Checker *c, const Node *n) {
    check_error(c, n, "expected a value");
}
void not_a_function(Checker *c, const Node *n) {
    check_error(c, n, "expected a function");
}
void takes_no_arguments(Checker *c, const Node *n) {
    check_error(c, n, "this takes no generic arguments");
}
void no_comptime_value(Checker *c, const Node *n, const char *name) {
    check_error(c, n,
                COMBINE(c->arena, "`", name,
                        "` is no comptime value: it is known only as the program runs"));
}
void no_field_name(Checker *c, const Node *n) {
    check_error(c, n, "a field is named by a name, or by the `name` of a type's field or variant");
}
void field_missing(Checker *c, const Node *n, const char *name) {
    check_error(c, n, COMBINE(c->arena, "the field `", name, "` is missing"));
}
void type_named_in_body(Checker *c, Span at) {
    diagnose(c->syntax, (Problem){.span = at,
                                  .text = "a name for a type is declared in a module, outside its "
                                          "functions and its `impl` blocks"});
}
void unsafe_impl_of_safe(Checker *c, const Node *n) {
    check_error(c, n, "an `unsafe impl` is of an `unsafe trait` alone");
}
void impl_of_tuple(Checker *c, const Node *n) {
    check_error(c, n, "a tuple with fields has no traits and no methods of its own: a struct does");
}
