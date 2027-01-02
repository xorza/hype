#include "dump.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/parser.h"
#include "syntax/token.h"
#include <string.h>

static const char *const nodes[] = {
    [N_FILE] = "File",
    [N_DOC] = "Doc",
    [N_HON] = "Hon",
    [N_ATTRIBUTE] = "Attribute",
    [N_WHEN] = "When",
    [N_FN] = "Fn",
    [N_EXTERN_LET] = "ExternLet",
    [N_TEST] = "Test",
    [N_INNER] = "Inner",
    [N_STATIC] = "Static",
    [N_USED_EFFECT] = "UsedEffect",
    [N_PARAM] = "Param",
    [N_TYPE_PARAM] = "TypeParam",
    [N_VALUE_PARAM] = "ValueParam",
    [N_STRUCT] = "Struct",
    [N_FIELD_DECL] = "FieldDecl",
    [N_MEMBERS] = "Members",
    [N_ITEMS] = "Items",
    [N_ENUM] = "Enum",
    [N_VARIANT] = "Variant",
    [N_TRAIT] = "Trait",
    [N_ASSOC_TYPE] = "AssocType",
    [N_EFFECT] = "Effect",
    [N_EFFECT_SET] = "EffectSet",
    [N_IMPL] = "Impl",
    [N_USE] = "Use",
    [N_LET] = "Let",
    [N_COMPTIME_LET] = "ComptimeLet",
    [N_COMPTIME_CHECK] = "ComptimeCheck",
    [N_DEFER] = "Defer",
    [N_NAME] = "Name",
    [N_MADE_NAME] = "MadeName",
    [N_NAME_TEXT] = "NameText",
    [N_INT] = "Int",
    [N_FLOAT] = "Float",
    [N_CHAR] = "Char",
    [N_TRUE] = "True",
    [N_FALSE] = "False",
    [N_STR] = "Str",
    [N_STR_TEXT] = "StrText",
    [N_LINE_END] = "LineEnd",
    [N_SUBST] = "Subst",
    [N_UNIT] = "Unit",
    [N_PAREN] = "Paren",
    [N_TUPLE] = "Tuple",
    [N_LABELED] = "Labeled",
    [N_STATED_TYPE] = "StatedType",
    [N_REST] = "Rest",
    [N_FIELDS] = "Fields",
    [N_FIELD_VALUE] = "FieldValue",
    [N_ARMS] = "Arms",
    [N_ARRAY] = "Array",
    [N_BLOCK] = "Block",
    [N_UNSAFE] = "Unsafe",
    [N_IF] = "If",
    [N_IS] = "Is",
    [N_MATCH] = "Match",
    [N_ARM] = "Arm",
    [N_VARIANT_NAME] = "VariantName",
    [N_WHILE] = "While",
    [N_LOOP] = "Loop",
    [N_FOR] = "For",
    [N_COMPTIME] = "Comptime",
    [N_WITH] = "With",
    [N_CLOSURE] = "Closure",
    [N_CLOSURE_PARAM] = "ClosureParam",
    [N_RETURN] = "Return",
    [N_BREAK] = "Break",
    [N_CONTINUE] = "Continue",
    [N_FAIL] = "Fail",
    [N_AWAIT] = "Await",
    [N_UNARY] = "Unary",
    [N_DYN] = "Dyn",
    [N_BINARY] = "Binary",
    [N_RANGE] = "Range",
    [N_ELSE] = "Else",
    [N_CATCH] = "Catch",
    [N_TRY] = "Try",
    [N_CALL] = "Call",
    [N_INDEX] = "Index",
    [N_GENERIC] = "Generic",
    [N_FIELD] = "Field",
    [N_MADE_FIELD] = "MadeField",
    [N_EXTERN_FN_TYPE] = "ExternFnType",
    [N_FN_TYPE] = "FnType",
    [N_MUT_BIND] = "MutBind",
    [N_WILDCARD] = "Wildcard",
    [N_ERROR] = "Error",
};
static const char *const roles[] = {
    [R_DOCS] = "docs",
    [R_WHEN] = "when",
    [R_ITEMS] = "items",
    [R_VALUE] = "value",
    [R_CONDITION] = "condition",
    [R_ATTRIBUTES] = "attributes",
    [R_VISIBILITY] = "visibility",
    [R_KIND] = "kind",
    [R_STAGE] = "stage",
    [R_ASYNCNESS] = "asyncness",
    [R_SAFETY] = "safety",
    [R_LINKAGE] = "linkage",
    [R_LIBRARY] = "library",
    [R_NAME] = "name",
    [R_MADE_NAME] = "made_name",
    [R_GENERICS] = "generics",
    [R_PARAMS] = "params",
    [R_VARIADIC] = "variadic",
    [R_RET] = "ret",
    [R_FROM] = "from",
    [R_EFFECTS] = "effects",
    [R_BODY] = "body",
    [R_PARAM] = "param",
    [R_FORM] = "form",
    [R_EFFECT] = "effect",
    [R_MUTABILITY] = "mutability",
    [R_TY] = "ty",
    [R_BOUND] = "bound",
    [R_DEFAULT] = "default",
    [R_MEMBERS] = "members",
    [R_VARIANTS] = "variants",
    [R_FIELDS] = "fields",
    [R_BOUNDS] = "bounds",
    [R_IMPLEMENTED] = "implemented",
    [R_PATH] = "path",
    [R_NAMES] = "names",
    [R_PATTERN] = "pattern",
    [R_PIECES] = "pieces",
    [R_SPEC] = "spec",
    [R_INNER] = "inner",
    [R_STATEMENTS] = "statements",
    [R_THEN] = "then",
    [R_OTHERWISE] = "otherwise",
    [R_SCRUTINEES] = "scrutinees",
    [R_ARMS] = "arms",
    [R_PATTERNS] = "patterns",
    [R_GUARD] = "guard",
    [R_ITERABLE] = "iterable",
    [R_CAPTURE] = "capture",
    [R_OP] = "op",
    [R_OPERAND] = "operand",
    [R_MARKS] = "marks",
    [R_LHS] = "lhs",
    [R_RHS] = "rhs",
    [R_START] = "start",
    [R_END] = "end",
    [R_LIMITS] = "limits",
    [R_HANDLER] = "handler",
    [R_CALLEE] = "callee",
    [R_ARGS] = "args",
    [R_BASE] = "base",
    [R_INDEX] = "index",
};
static const char *const tags[] = {
    [V_PRIVATE] = "Private",
    [V_PARENT] = "Parent",
    [V_PACKAGE] = "Package",
    [V_EXPORTED] = "Exported",
    [V_TEST] = "Test",
    [V_BENCH] = "Bench",
    [V_ANY] = "Any",
    [V_COMPTIME] = "Comptime",
    [V_GPU] = "Gpu",
    [V_PLAIN] = "Plain",
    [V_ASYNC] = "Async",
    [V_SAFE] = "Safe",
    [V_UNSAFE] = "Unsafe",
    [V_OWN] = "Own",
    [V_EXTERN] = "Extern",
    [V_DYN] = "Dyn",
    [V_SHARED] = "Shared",
    [V_MUTABLE] = "Mutable",
    [V_BY_REF] = "ByRef",
    [V_BY_VALUE] = "ByValue",
    [V_NEG] = "Neg",
    [V_NOT] = "Not",
    [V_DEREF] = "Deref",
    [V_DEREF_MUT] = "DerefMut",
    [V_REF] = "Ref",
    [V_REF_MUT] = "RefMut",
    [V_HALF_OPEN] = "HalfOpen",
    [V_CLOSED] = "Closed",
    [V_MUL] = "Mul",
    [V_DIV] = "Div",
    [V_REM] = "Rem",
    [V_ADD] = "Add",
    [V_SUB] = "Sub",
    [V_SHL] = "Shl",
    [V_SHR] = "Shr",
    [V_BIT_AND] = "BitAnd",
    [V_BIT_XOR] = "BitXor",
    [V_BIT_OR] = "BitOr",
    [V_EQ] = "Eq",
    [V_NE] = "Ne",
    [V_LT] = "Lt",
    [V_LE] = "Le",
    [V_GT] = "Gt",
    [V_GE] = "Ge",
    [V_AND] = "And",
    [V_OR] = "Or",
    [V_ASSIGN] = "Assign",
    [V_ADD_ASSIGN] = "AddAssign",
    [V_SUB_ASSIGN] = "SubAssign",
    [V_MUL_ASSIGN] = "MulAssign",
    [V_DIV_ASSIGN] = "DivAssign",
    [V_REM_ASSIGN] = "RemAssign",
    [V_BIT_AND_ASSIGN] = "BitAndAssign",
    [V_BIT_OR_ASSIGN] = "BitOrAssign",
    [V_BIT_XOR_ASSIGN] = "BitXorAssign",
    [V_SHL_ASSIGN] = "ShlAssign",
    [V_SHR_ASSIGN] = "ShrAssign",
};

static void show(const Syntax *s, const Node *node, Buffer *out, size_t depth) {
    write_string(out, nodes[node->kind]);
    for (size_t i = 0; i < node->count; i++) {
        const Field *const field = &node->fields[i];
        if (field->kind != TAG && !(field->kind == TOKEN && field->value.token)) {
            continue;
        }
        write_string(out, " ");
        write_string(out, roles[field->role]);
        write_string(out, "=");
        if (field->kind == TAG) {
            write_string(out, tags[field->value.tag]);
        } else {
            append(out, spelling(s, field->value.token));
        }
    }
    const Kind k = node->first->kind;
    if (!node->count && node->first == node->last && k != T_NL && k != T_BLOCK_LINE && k != T_EOF) {
        write_string(out, " ");
        Text token = spelling(s, node->first);
        const char *nl = memchr(token.data, '\n', token.length);
        if (nl) {
            token.length = (size_t)(nl - token.data);
            if (token.length && token.data[token.length - 1] == '\r') {
                --token.length;
            }
        }
        append(out, token);
    }
    write_string(out, "\n");
    for (size_t i = 0; i < node->count; i++) {
        const Field *const field = &node->fields[i];
        if ((field->kind != CHILD && field->kind != LIST) || !field->value.node) {
            continue;
        }
        repeat(out, ' ', depth + 2);
        write_string(out, roles[field->role]);
        if (field->kind == CHILD) {
            write_string(out, ": ");
            show(s, field->value.node, out, depth + 2);
        } else {
            write_string(out, ":\n");
            for (const Node *n = field->value.node; n; n = n->next) {
                repeat(out, ' ', depth + 4);
                show(s, n, out, depth + 4);
            }
        }
    }
}

void describe(Syntax *s, Grammar grammar, Buffer *out) {
    const Node *root = parse(s, grammar);
    report(&s->problems, &s->file, out);
    if (out->length) {
        write_string(out, "\n");
    }
    show(s, root, out, 0);
}
