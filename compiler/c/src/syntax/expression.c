#include "expression.h"
#include "item.h"
#include "node.h"
#include "parser.h"
#include "syntax_error.h"
#include "token.h"
#include "type_lists.h"

typedef enum {
    NONE,
    ASSIGNMENT,
    FALLBACK,
    RANGE,
    OR,
    AND,
    COMPARE,
    BIT_OR,
    BIT_XOR,
    BIT_AND,
    SHIFT,
    SUM,
    PRODUCT,
    PREFIX
} Power;
typedef struct {
    Power power;
    Tag op;
} Operator;
static const Operator operators[T_GT + 1] = {
    [T_STAR] = {.power = PRODUCT, .op = V_MUL},
    [T_SLASH] = {.power = PRODUCT, .op = V_DIV},
    [T_PERCENT] = {.power = PRODUCT, .op = V_REM},
    [T_PLUS] = {.power = SUM, .op = V_ADD},
    [T_MINUS] = {.power = SUM, .op = V_SUB},
    [T_SHL] = {.power = SHIFT, .op = V_SHL},
    [T_AMP] = {.power = BIT_AND, .op = V_BIT_AND},
    [T_CARET] = {.power = BIT_XOR, .op = V_BIT_XOR},
    [T_PIPE] = {.power = BIT_OR, .op = V_BIT_OR},
    [T_EQ_EQ] = {.power = COMPARE, .op = V_EQ},
    [T_NE] = {.power = COMPARE, .op = V_NE},
    [T_LT] = {.power = COMPARE, .op = V_LT},
    [T_LE] = {.power = COMPARE, .op = V_LE},
    [T_AND] = {.power = AND, .op = V_AND},
    [T_OR] = {.power = OR, .op = V_OR},
    [T_EQ] = {.power = ASSIGNMENT, .op = V_ASSIGN},
    [T_PLUS_EQ] = {.power = ASSIGNMENT, .op = V_ADD_ASSIGN},
    [T_MINUS_EQ] = {.power = ASSIGNMENT, .op = V_SUB_ASSIGN},
    [T_STAR_EQ] = {.power = ASSIGNMENT, .op = V_MUL_ASSIGN},
    [T_SLASH_EQ] = {.power = ASSIGNMENT, .op = V_DIV_ASSIGN},
    [T_PERCENT_EQ] = {.power = ASSIGNMENT, .op = V_REM_ASSIGN},
    [T_AMP_EQ] = {.power = ASSIGNMENT, .op = V_BIT_AND_ASSIGN},
    [T_PIPE_EQ] = {.power = ASSIGNMENT, .op = V_BIT_OR_ASSIGN},
    [T_CARET_EQ] = {.power = ASSIGNMENT, .op = V_BIT_XOR_ASSIGN},
    [T_SHL_EQ] = {.power = ASSIGNMENT, .op = V_SHL_ASSIGN},
    [T_ELSE] = {.power = FALLBACK},
    [T_CATCH] = {.power = FALLBACK},
    [T_IS] = {.power = COMPARE},
    [T_DOTS] = {.power = RANGE, .op = V_HALF_OPEN},
    [T_INCLUSIVE] = {.power = RANGE, .op = V_CLOSED}};

// One that begins with a `>` is a token for each of its characters, as two of them may close two
// lists of types.
static const Operator greater = {.power = COMPARE, .op = V_GT},
                      greater_equal = {.power = COMPARE, .op = V_GE},
                      shift_right = {.power = SHIFT, .op = V_SHR},
                      shift_right_assign = {.power = ASSIGNMENT, .op = V_SHR_ASSIGN};

static Power power_of(Tag op) {
    switch (op) {
    case V_GT:
        return greater.power;
    case V_GE:
        return greater_equal.power;
    case V_SHR:
        return shift_right.power;
    case V_SHR_ASSIGN:
        return shift_right_assign.power;
    default: {
        size_t kind = 0;
        while (operators[kind].op != op) {
            ++kind;
        }
        return operators[kind].power;
    }
    }
}
bool same_power(Tag a, Tag b) {
    return a == b || power_of(a) == power_of(b);
}

// The operator that is next, of the power NONE where none is.
static Operator next_operator(const Parser *p) {
    if (peek(p) != T_GT) {
        return operators[peek(p)];
    }
    const Kind next = touches_next(p, 0) ? nth(p, 1) : T_NL;
    if (next == T_EQ) {
        return greater_equal;
    }
    if (next != T_GT) {
        return greater;
    }
    return nth(p, 2) == T_EQ && touches_next(p, 1) ? shift_right_assign : shift_right;
}
static Operator take_operator(Parser *p) {
    const Operator op = next_operator(p);
    if (!eat(p, T_GT)) {
        bump(p);
        return op;
    }
    p->at += op.op == V_SHR_ASSIGN ? 2 : op.op != V_GT;
    // A line's end is a token after a `>`, and after no other operator.
    newlines(p);
    return op;
}

static Node *primary(Parser *p);
static Node *binary(Parser *p, Power min);
static Node *pattern(Parser *p);

static bool is_block(const Node *n) {
    switch (n->kind) {
    case N_IF:
    case N_MATCH:
    case N_FOR:
    case N_WHILE:
    case N_LOOP:
    case N_WITH:
    case N_BLOCK:
    case N_COMPTIME:
        return true;
    default:
        return false;
    }
}
static bool last_comma(const Parser *p) {
    return p->at - p->s->tokens >= 2 && p->at[-1].kind == T_RP && p->at[-2].kind == T_COMMA;
}
// Tells of parentheses around the whole of `n`, which ends where what it stands in goes on. A block
// before the block of a head is easier to read in them.
static void refuse_parens(Parser *p, const Node *n) {
    if (n->kind != N_PAREN || last_comma(p)) {
        return;
    }
    const Node *inner = required(n, R_INNER);
    if (inner->kind != N_ELSE && inner->kind != N_CATCH && inner->kind != N_PAREN &&
        !is_block(inner)) {
        problem(p, n->first, ERR_NEEDLESS_PARENS);
    }
}
static Node *part(Parser *p, Power min) {
    Node *n = binary(p, min);
    refuse_parens(p, n);
    return n;
}
// What stands before a block.
static Node *head(Parser *p) {
    return part(p, RANGE);
}
static Node *pattern(Parser *p) {
    return part(p, BIT_OR);
}
static Node *reading_type(Parser *p, Reads reads, Power min) {
    const Reads around = p->reads;
    p->reads = reads;
    Node *n = binary(p, min);
    p->reads = around;
    return n;
}
// It holds no comparison and no shift, as a `>` may close the list of types that it is in, and
// nothing that binds as loosely.
Node *ty(Parser *p) {
    Node *n = reading_type(p, READS_TYPE, SUM);
    refuse_parens(p, n);
    return n;
}
void refuse_unit(Parser *p, const Node *ret) {
    if (ret && ret->kind == N_UNIT) {
        problem(p, ret->first, ERR_UNIT_RESULT);
    }
}
static Node *assignment(Parser *p, Node *lhs) {
    const Operator op = take_operator(p);
    Node *rhs = binary(p, FALLBACK);
    return MAKE(p, lhs->first, BINARY, TAG_OF(OP, op.op), CHILD_OF(LHS, lhs), CHILD_OF(RHS, rhs));
}
static Node *refuse_assignment(Parser *p, Node *value) {
    while (next_operator(p).power == ASSIGNMENT) {
        problem(p, p->at, ERR_ASSIGNMENT_AS_VALUE);
        value = assignment(p, value);
    }
    return value;
}
static Node *action(Parser *p) {
    Node *lhs = binary(p, FALLBACK);
    if (next_operator(p).power == ASSIGNMENT) {
        lhs = assignment(p, lhs);
    }
    return refuse_assignment(p, lhs);
}
Node *expression(Parser *p) {
    Node *value = binary(p, FALLBACK);
    return refuse_assignment(p, value);
}
static bool suffix(Kind k) {
    return k == T_DOT || k == T_LP || k == T_LB || k == T_QUESTION;
}

static Node *unary(Parser *p) {
    const Token *start = p->at;
    const Kind k = peek(p);
    Tag op = V_NEG;
    switch (k) {
    case T_MINUS:
        break;
    case T_BANG:
        op = V_NOT;
        break;
    case T_DYN:
        break;
    case T_STAR:
        op = nth(p, 1) == T_MUT ? V_DEREF_MUT : V_DEREF;
        break;
    case T_AMP:
    case T_AND:
        op = nth(p, 1) == T_MUT ? V_REF_MUT : V_REF;
        break;
    default:
        return postfix(p);
    }
    if (k == T_MINUS && (nth(p, 1) == T_INT || nth(p, 1) == T_FLOAT) && suffix(nth(p, 2))) {
        problem(p, start, ERR_MINUS_BEFORE_NUMBER);
    }
    if ((k == T_MINUS || k == T_BANG) && nth(p, 1) == k) {
        problem(p, start, ERR_OPERATOR_TWICE);
    }
    bump(p);
    if (op == V_DEREF_MUT || op == V_REF_MUT) {
        bump(p);
    }
    Node *operand = NULL;
    if (enter(p)) {
        operand = unary(p);
        --p->depth;
    } else {
        operand = leaf(p, p->at, N_ERROR);
    }
    if (k == T_DYN) {
        Node *traits = p->reads == READS_TYPE_GIVEN ? NULL : marks(p);
        return MAKE(p, start, DYN, CHILD_OF(TY, operand), LIST_OF(MARKS, traits));
    }
    Node *node = MAKE(p, start, UNARY, TAG_OF(OP, op), CHILD_OF(OPERAND, operand));
    if (k == T_AND) {
        node = MAKE(p, start, UNARY, TAG_OF(OP, V_REF), CHILD_OF(OPERAND, node));
    }
    return node;
}

static bool open_end(const Parser *p) {
    return peek(p) == T_DOTS && nth(p, 1) == T_RB;
}

static Node *binary(Parser *p, Power min) {
    if (!enter(p)) {
        return leaf(p, p->at, N_ERROR);
    }
    Node *lhs = unary(p);
    while (next_operator(p).power >= min && !open_end(p)) {
        if (p->block_end == p->at) {
            problem(p, p->at, ERR_AFTER_BLOCK);
        }
        if (next_operator(p).power == COMPARE && lhs->kind == N_UNARY &&
            tag_of(lhs, R_OP) == V_NOT) {
            problem(p, lhs->first, ERR_NOT_BEFORE_COMPARISON);
        }
        const Token *start = lhs->first;
        const Kind k = peek(p);
        const Operator op = take_operator(p);
        if (k == T_CATCH) {
            const Token *binding = NULL;
            if (!eat(p, T_BLANK)) {
                binding = name(p);
                if (!binding) {
                    break;
                }
            }
            Node *handler = block(p);
            p->block_end = p->at;
            lhs = MAKE(p, start, CATCH, CHILD_OF(VALUE, lhs), TOKEN_OF(NAME, binding),
                       CHILD_OF(HANDLER, handler));
        } else {
            const Power tighter = op.power == FALLBACK ? op.power : (Power)(op.power + 1);
            Node *rhs = k == T_IS ? pattern(p) : binary(p, tighter);
            if (k == T_ELSE) {
                if (rhs->kind == N_BINARY || rhs->kind == N_RANGE || rhs->kind == N_IS) {
                    problem(p, rhs->first, ERR_LONG_FALLBACK);
                }
                lhs = MAKE(p, start, ELSE, CHILD_OF(VALUE, lhs), CHILD_OF(OTHERWISE, rhs));
            } else if (k == T_IS) {
                lhs = MAKE(p, start, IS, CHILD_OF(VALUE, lhs), CHILD_OF(PATTERN, rhs));
            } else if (op.power == RANGE) {
                lhs = MAKE(p, start, RANGE, CHILD_OF(START, lhs), CHILD_OF(END, rhs),
                           TAG_OF(LIMITS, op.op));
            } else {
                lhs = MAKE(p, start, BINARY, TAG_OF(OP, op.op), CHILD_OF(LHS, lhs),
                           CHILD_OF(RHS, rhs));
            }
        }
        if (op.power == RANGE && operators[peek(p)].power == RANGE) {
            problem(p, p->at, ERR_CHAINED_RANGE);
        }
        if (op.power == COMPARE && next_operator(p).power == COMPARE) {
            problem(p, p->at, ERR_CHAINED_COMPARISON);
        }
    }
    --p->depth;
    return lhs;
}

static Node *index_arg(Parser *p) {
    const Token *start = p->at;
    if (operators[peek(p)].power == RANGE) {
        const Tag limits = operators[bump(p)->kind].op;
        Node *end = binary(p, OR);
        return MAKE(p, start, RANGE, CHILD_OF(START, NULL), CHILD_OF(END, end),
                    TAG_OF(LIMITS, limits));
    }
    Node *value = expression(p);
    if (!open_end(p)) {
        return value;
    }
    // It ends what stands before it as a range with an end does.
    if (p->block_end == p->at) {
        problem(p, p->at, ERR_AFTER_BLOCK);
    }
    if (value->kind == N_ELSE) {
        problem(p, required(value, R_OTHERWISE)->first, ERR_LONG_FALLBACK);
    }
    bump(p);
    return MAKE(p, start, RANGE, CHILD_OF(START, value), CHILD_OF(END, NULL),
                TAG_OF(LIMITS, V_HALF_OPEN));
}
// What stands in the `< >` after a name: a type, a value that a type is generic over, or a type
// stated of a trait.
static Node *type_argument(Parser *p) {
    if (peek(p) != T_IDENT || nth(p, 1) != T_EQ) {
        return binary(p, SUM);
    }
    const Token *start = bump(p);
    bump(p);
    Node *stated = ty(p);
    return MAKE(p, start, STATED_TYPE, TOKEN_OF(NAME, start), CHILD_OF(VALUE, stated));
}
// Reports each stated type among `args` that an argument follows.
static void refuse_stated_first(Parser *p, const Node *args) {
    const Node *last = NULL;
    for (const Node *arg = args; arg; arg = arg->next) {
        last = arg->kind == N_STATED_TYPE ? last : arg;
    }
    for (const Node *arg = args; last && arg != last; arg = arg->next) {
        if (arg->kind == N_STATED_TYPE) {
            problem(p, arg->first, ERR_STATED_BEFORE_ARGUMENT);
        }
    }
}
static bool worded_pattern(const Parser *p) {
    if (peek(p) != T_IDENT && peek(p) != T_LP) {
        return false;
    }
    size_t depth = 0;
    bool word = false;
    Kind previous = T_NL;
    for (const Token *it = p->at; it < p->limit; ++it) {
        const Kind k = it->kind;
        if (k == T_LP || k == T_LB || k == T_LT) {
            ++depth;
        } else if ((k == T_RP || k == T_RB || k == T_GT) && depth) {
            --depth;
        } else if (!depth) {
            if (k == T_EQ || k == T_COLON) {
                return word;
            }
            if (k != T_IDENT && k != T_DOT && k != T_PIPE) {
                return false;
            }
        } else if (k == T_LC || k == T_RC || k == T_NL || k == T_EOF) {
            return false;
        } else if (k == T_LET ||
                   (k == T_MUT && previous != T_AMP && previous != T_AND && previous != T_STAR)) {
            word = true;
        }
        previous = k;
    }
    return false;
}
static Node *name_pattern(Parser *p, Naming naming, ParseOne read) {
    const Naming around = p->naming;
    p->naming = naming;
    Node *node = read(p);
    p->naming = around;
    return node;
}
static bool own_word(const Parser *p) {
    return peek(p) == T_MUT || (peek(p) == T_LET && p->naming != PLAIN_PATTERN);
}
static Naming take_word(Parser *p) {
    if (p->naming == COVERED_LET || p->naming == COVERED_MUT) {
        problem(p, p->at, ERR_SECOND_WORD);
    }
    return bump(p)->kind == T_MUT ? COVERED_MUT : COVERED_LET;
}
static Node *covered(Parser *p, const Token *word, Naming naming, ParseOne read) {
    const Kind k = peek(p);
    const Kind next = nth(p, 1);
    const bool brackets =
        k == T_LP || k == T_DOT ||
        (k == T_IDENT && (next == T_LP || next == T_LB || next == T_LT || next == T_DOT));
    if (naming == COVERED_MUT && !brackets) {
        const Token *id = name(p);
        return id ? MAKE(p, word, MUT_BIND, TOKEN_OF(NAME, id)) : NULL;
    }
    return name_pattern(p, naming, read);
}
static Node *new_name(Parser *p, Naming naming, const Token *id) {
    if (naming == COVERED_MUT) {
        return MAKE(p, id, MUT_BIND, TOKEN_OF(NAME, id));
    }
    if (naming == EACH_WORD) {
        problem(p, id, ERR_NAME_WITHOUT_WORD);
    }
    return leaf(p, id, N_NAME);
}
static bool arg_end(const Parser *p) {
    return nth(p, 1) == T_COMMA || nth(p, 1) == T_RP;
}
static Node *argument(Parser *p) {
    const Token *start = p->at;
    if (peek(p) == T_DOTS && arg_end(p)) {
        bump(p);
        return leaf(p, start, N_REST);
    }
    if (own_word(p) && nth(p, 1) == T_IDENT && nth(p, 2) == T_COLON &&
        (nth(p, 3) == T_COMMA || nth(p, 3) == T_RP)) {
        const Naming naming = take_word(p);
        const Token *id = bump(p);
        Node *value = new_name(p, naming, id);
        bump(p);
        return MAKE(p, start, LABELED, TOKEN_OF(NAME, id), CHILD_OF(VALUE, value));
    }
    if (peek(p) != T_IDENT || nth(p, 1) != T_COLON) {
        return expression(p);
    }
    bump(p);
    Node *value = arg_end(p) ? new_name(p, p->naming, start) : NULL;
    bump(p);
    if (!value) {
        value = expression(p);
    }
    return MAKE(p, start, LABELED, TOKEN_OF(NAME, start), CHILD_OF(VALUE, value));
}
static Node *call_arg(Parser *p) {
    return peek(p) == T_COMPTIME ? comptime(p, FIELDS) : argument(p);
}

static bool name_open_beside(const Parser *p, size_t n) {
    return nth(p, n + 1) == T_NAME_OPEN && touches_next(p, n);
}
bool at_made_name(const Parser *p) {
    return peek(p) == T_NAME_OPEN || (peek(p) == T_IDENT && name_open_beside(p, 0));
}
// The name that is put together here: letters and `${ }` with nothing between them.
Node *pieced_name(Parser *p) {
    const Token *start = p->at;
    List pieces = {0};
    bool goes_on = true;
    while (goes_on) {
        const Token *at = p->at;
        if (eat(p, T_IDENT)) {
            add(&pieces, leaf(p, at, N_NAME_TEXT));
        } else {
            bump(p);
            const Reads around = p->reads;
            p->reads = READS_VALUE;
            add(&pieces, expression(p));
            p->reads = around;
            if (!expect(p, T_RC)) {
                recover(p, SKIP_BRACE, T_COLON);
                eat(p, T_RC);
            }
        }
        const Token *last = p->at - 1;
        goes_on =
            last->span.end == p->at->span.start && (peek(p) == T_IDENT || peek(p) == T_NAME_OPEN);
    }
    return MAKE(p, start, MADE_NAME, LIST_OF(PIECES, pieces.head));
}

Node *member_name(Parser *p) {
    if (at_made_name(p)) {
        return pieced_name(p);
    }
    const Token *start = p->at;
    if (peek(p) != T_IDENT) {
        expected(p, EXPECT_TOKEN, T_IDENT);
    } else if (nth(p, 1) == T_DOT) {
        problem(p, start, ERR_BARE_NAME_IN_LOOP);
    } else {
        bump(p);
        return leaf(p, start, N_NAME);
    }
    recover(p, SKIP_BRACE, T_COLON);
    return leaf(p, start, N_ERROR);
}

Node *postfix(Parser *p) {
    const Token *start = p->at;
    Node *node = primary(p);
    if (is_block(node)) {
        p->block_end = p->at;
    }
    for (;;) {
        if (suffix(peek(p)) && p->at == p->block_end) {
            problem(p, p->at, ERR_AFTER_BLOCK);
        }
        if (peek(p) == T_LP || at_effects(p)) {
            Node *named = effects(p);
            expect(p, T_LP);
            Node *args = commas(p, T_RP, call_arg);
            node = MAKE(p, start, CALL, CHILD_OF(CALLEE, node), LIST_OF(EFFECTS, named),
                        LIST_OF(ARGS, args));
        } else if (peek(p) == T_LB && p->reads == READS_VALUE) {
            bump(p);
            const Naming around = p->naming;
            p->naming = PLAIN_PATTERN;
            Node *index = index_arg(p);
            p->naming = around;
            if (peek(p) == T_COMMA) {
                problem(p, p->at, ERR_TYPES_IN_BRACKETS);
                recover(p, SKIP_LINE, T_LC);
            } else if (peek(p) != T_RB) {
                expected(p, EXPECT_TOKEN, T_RB);
                recover(p, SKIP_LINE, T_LC);
            }
            expect(p, T_RB);
            node = MAKE(p, start, INDEX, CHILD_OF(BASE, node), CHILD_OF(INDEX, index));
        } else if ((peek(p) == T_LT || peek(p) == T_LB) &&
                   (node->kind == N_NAME || node->kind == N_FIELD || node->kind == N_MADE_FIELD) &&
                   at_type_list(p)) {
            const Naming around = p->naming;
            p->naming = PLAIN_PATTERN;
            Node *args = type_list(p, type_argument);
            p->naming = around;
            refuse_stated_first(p, args);
            node = MAKE(p, start, GENERIC, CHILD_OF(BASE, node), LIST_OF(ARGS, args));
        } else if (eat(p, T_DOT)) {
            if (peek(p) == T_AWAIT) {
                if (node->kind != N_CALL) {
                    problem(p, p->at, ERR_AWAIT_OF_NO_CALL);
                }
                bump(p);
                if (expect(p, T_LP)) {
                    expect(p, T_RP);
                }
                node = MAKE(p, start, AWAIT, CHILD_OF(VALUE, node));
            } else if (at_made_name(p)) {
                Node *made = pieced_name(p);
                node = MAKE(p, start, MADE_FIELD, CHILD_OF(BASE, node), CHILD_OF(NAME, made));
            } else if (peek(p) == T_IDENT || peek(p) == T_MOVE || peek(p) == T_DROP) {
                const Token *field = bump(p);
                node = MAKE(p, start, FIELD, CHILD_OF(BASE, node), TOKEN_OF(NAME, field));
            } else {
                expected(p, EXPECT_TOKEN, T_IDENT);
                break;
            }
        } else if (eat(p, T_QUESTION)) {
            node = MAKE(p, start, TRY, CHILD_OF(VALUE, node));
        } else {
            break;
        }
    }
    return node;
}

Node *string_literal(Parser *p) {
    const Token *start = bump(p);
    const bool multi = start->kind == T_BLOCK_START;
    List pieces = {0};
    for (;;) {
        const Token *at = p->at;
        const Kind k = peek(p);
        if (!multi && (k == T_BLOCK_LINE || k == T_BLOCK_END)) {
            break;
        }
        if (k == T_BLOCK_LINE || k == T_STR_TEXT || k == T_BLOCK_TEXT) {
            bump(p);
            add(&pieces, leaf(p, at, k == T_BLOCK_LINE ? N_LINE_END : N_STR_TEXT));
        } else if (eat(p, T_OPEN)) {
            const Reads around = p->reads;
            p->reads = READS_VALUE;
            Node *value = expression(p);
            p->reads = around;
            const Token *spec = peek(p) == T_FORMAT ? bump(p) : NULL;
            const Kind after = peek(p);
            if (!eat(p, T_CLOSE) && after != T_NL && after != T_EOF && after != T_BLOCK_LINE &&
                after != T_BLOCK_END) {
                expected(p, EXPECT_TOKEN, T_CLOSE);
                recover(p, SKIP_LINE, T_EOF);
                eat(p, T_CLOSE);
            }
            add(&pieces, MAKE(p, at, SUBST, CHILD_OF(VALUE, value), TOKEN_OF(SPEC, spec)));
        } else {
            if (k == T_STR_END || k == T_BLOCK_END) {
                bump(p);
            }
            break;
        }
    }
    return MAKE(p, start, STR, LIST_OF(PIECES, pieces.head));
}

Node *statement(Parser *p) {
    const Token *start = p->at;
    const Kind k = peek(p);
    if (at_item(p)) {
        problem(p, start, ERR_ITEM_IN_BODY);
        return item(p);
    }
    if (at_constant(p)) {
        return parse_local_constant(p);
    }
    if (eat(p, T_DEFER)) {
        Node *value = action(p);
        return MAKE(p, start, DEFER, CHILD_OF(VALUE, value));
    }
    Node *binding = NULL;
    if (k == T_LET || k == T_MUT) {
        const Token *word = bump(p);
        if (k == T_LET && peek(p) == T_MUT) {
            problem(p, p->at, ERR_LET_MUT);
            word = bump(p);
        }
        binding = covered(p, word, word->kind == T_MUT ? COVERED_MUT : COVERED_LET, pattern);
        if (!binding) {
            return error_line(p, start);
        }
    } else if (worded_pattern(p)) {
        binding = name_pattern(p, EACH_WORD, pattern);
    } else {
        if (k == T_DOT && nth(p, 1) == T_IDENT) {
            problem(p, p->at, ERR_VARIANT_FIRST);
        }
        return action(p);
    }
    Node *type = eat(p, T_COLON) ? ty(p) : NULL;
    expect(p, T_EQ);
    Node *value = expression(p);
    return MAKE(p, start, LET, CHILD_OF(PATTERN, binding), CHILD_OF(TY, type),
                CHILD_OF(VALUE, value));
}

static Node *field_value(Parser *p) {
    if (peek(p) == T_COMPTIME) {
        return comptime(p, FIELDS);
    }
    const Token *start = p->at;
    Node *field = member_name(p);
    const Kind next = nth(p, 1);
    Node *value = NULL;
    if (field->kind == N_NAME && peek(p) == T_COLON && (next == T_COMMA || next == T_RC)) {
        value = leaf(p, start, N_NAME);
    }
    expect(p, T_COLON);
    if (!value) {
        value = expression(p);
    }
    return MAKE(p, start, FIELD_VALUE, CHILD_OF(NAME, field), CHILD_OF(VALUE, value));
}

static Node *arm(Parser *p);
static Node *body_of(Parser *p, Body body) {
    const Token *start = p->at;
    if (!enter(p)) {
        return leaf(p, p->at, N_ERROR);
    }
    Node *node = NULL;
    if (body == STATEMENTS) {
        if (expect(p, T_LC)) {
            const Reads around = p->reads;
            p->reads = READS_VALUE;
            List statements = {0};
            for (;;) {
                newlines(p);
                stray(p, docs(p, T_DOC));
                if (peek(p) == T_RC || peek(p) == T_EOF) {
                    break;
                }
                const Token *before = p->at;
                add(&statements, statement(p));
                end_line(p, before);
            }
            p->reads = around;
            expect(p, T_RC);
            node = MAKE(p, start, BLOCK, LIST_OF(STATEMENTS, statements.head));
        } else {
            node = leaf(p, start, N_ERROR);
        }
    } else if (body == MEMBERS) {
        Node *members = braces(p, member);
        node = MAKE(p, start, MEMBERS, LIST_OF(MEMBERS, members));
    } else if (body == FIELDS) {
        Node *fields = braces(p, field_value);
        node = MAKE(p, start, FIELDS, LIST_OF(FIELDS, fields));
    } else if (body == ITEMS) {
        const bool names_functions = p->names_functions;
        p->names_functions = true;
        Node *items = item_body(p);
        p->names_functions = names_functions;
        node = MAKE(p, start, ITEMS, LIST_OF(ITEMS, items));
    } else {
        Node *arms = braces(p, arm);
        node = MAKE(p, start, ARMS, LIST_OF(ARMS, arms));
    }
    --p->depth;
    return node;
}
Node *block(Parser *p) {
    return body_of(p, STATEMENTS);
}

static Node *condition(Parser *p) {
    if (peek(p) != T_LET) {
        return head(p);
    }
    const Token *start = bump(p);
    problem(p, start, ERR_LET_CONDITION);
    pattern(p);
    expect(p, T_EQ);
    head(p);
    return leaf(p, start, N_ERROR);
}
static Node *conditional(Parser *p, Body body) {
    const Token *start = bump(p);
    Node *test = condition(p);
    Node *then = body_of(p, body);
    Node *otherwise = NULL;
    if (eat(p, T_ELSE)) {
        if (peek(p) != T_IF) {
            otherwise = body_of(p, body);
        } else if (enter_link(p)) {
            otherwise = conditional(p, body);
            --p->links;
        } else {
            otherwise = leaf(p, p->at, N_ERROR);
        }
    }
    return MAKE(p, start, IF, CHILD_OF(CONDITION, test), CHILD_OF(THEN, then),
                CHILD_OF(OTHERWISE, otherwise));
}
static Node *for_loop(Parser *p, Body body) {
    const Token *start = bump(p);
    Node *binding = pattern(p);
    expect(p, T_IN);
    Node *iterable = head(p);
    Node *loop_body = body_of(p, body);
    return MAKE(p, start, FOR, CHILD_OF(PATTERN, binding), CHILD_OF(ITERABLE, iterable),
                CHILD_OF(BODY, loop_body));
}
static Node *terms(Parser *p, Power min) {
    List list = {0};
    do {
        add(&list, part(p, min));
    } while (eat(p, T_COMMA));
    return list.head;
}
static Node *arm(Parser *p) {
    if (peek(p) == T_COMPTIME) {
        return comptime(p, ARMS);
    }
    const Token *start = p->at;
    Node *patterns = terms(p, BIT_OR);
    Node *guard = eat(p, T_IF) ? condition(p) : NULL;
    expect(p, T_FAT_ARROW);
    Node *value = action(p);
    // Of a block that nothing closes it is not known what it holds.
    if (value->last < p->sure_end && only_expression(value)) {
        problem(p, value->first, ERR_BLOCK_AS_ARM);
    }
    return MAKE(p, start, ARM, LIST_OF(PATTERNS, patterns), CHILD_OF(GUARD, guard),
                CHILD_OF(VALUE, value));
}
static Node *picked_arm(Parser *p) {
    if (peek(p) != T_COMPTIME) {
        return arm(p);
    }
    problem(p, p->at, ERR_COMPTIME_IN_PICKED_ARMS);
    if (!enter(p)) {
        return leaf(p, p->at, N_ERROR);
    }
    Node *node = arm(p);
    --p->depth;
    return node;
}
static Node *match_expression(Parser *p, ParseOne parse_arm) {
    const Token *start = bump(p);
    Node *values = terms(p, RANGE);
    Node *arms = braces(p, parse_arm);
    return MAKE(p, start, MATCH, LIST_OF(SCRUTINEES, values), LIST_OF(ARMS, arms));
}
Node *comptime(Parser *p, Body body) {
    const Token *start = bump(p);
    Node *inner = NULL;
    if (peek(p) == T_IF) {
        inner = conditional(p, body);
    } else if (peek(p) == T_FOR) {
        inner = for_loop(p, body);
    } else if (peek(p) == T_MATCH) {
        if (body != STATEMENTS) {
            problem(p, p->at, ERR_COMPTIME_MATCH_IN_LIST);
        }
        inner = match_expression(p, picked_arm);
    } else {
        expected(p, EXPECT_TOKEN, T_IF);
        return leaf(p, start, N_ERROR);
    }
    return MAKE(p, start, COMPTIME, CHILD_OF(INNER, inner));
}

static Node *closure_param(Parser *p) {
    const Token *start = p->at;
    if (!enter(p)) {
        return leaf(p, p->at, N_ERROR);
    }
    Node *binding = postfix(p);
    --p->depth;
    refuse_parens(p, binding);
    Node *type = eat(p, T_COLON) ? ty(p) : NULL;
    return MAKE(p, start, CLOSURE_PARAM, CHILD_OF(PATTERN, binding), CHILD_OF(TY, type));
}
static Node *fn_type_param(Parser *p) {
    return peek(p) == T_IDENT && nth(p, 1) == T_COLON ? param(p) : ty(p);
}
// A `+` or a `from` after the result is the function type's own: that of a `dyn` or of another
// function type stands in parentheses.
static Node *fn_type_result(Parser *p) {
    if (!eat(p, T_ARROW)) {
        return NULL;
    }
    Node *ret = reading_type(p, READS_TYPE_GIVEN, PREFIX);
    refuse_unit(p, ret);
    const Node *inner = ret->kind == N_PAREN ? required(ret, R_INNER) : ret;
    if (inner->kind != N_DYN && inner->kind != N_FN_TYPE) {
        refuse_parens(p, ret);
    }
    return ret;
}
static Node *function_expression(Parser *p) {
    const Token *start = p->at;
    const Tag asyncness = eat(p, T_ASYNC) ? V_ASYNC : V_PLAIN;
    if (eat(p, T_FN)) {
        Node *named = effects(p);
        Node *params = expect(p, T_LP) ? commas(p, T_RP, fn_type_param) : NULL;
        Node *ret = fn_type_result(p);
        Node *from = borrowed(p, ret);
        Node *traits = marks(p);
        return MAKE(p, start, FN_TYPE, TAG_OF(ASYNCNESS, asyncness), LIST_OF(PARAMS, params),
                    CHILD_OF(RET, ret), LIST_OF(FROM, from), LIST_OF(EFFECTS, named),
                    LIST_OF(MARKS, traits));
    }
    const Tag capture = eat(p, T_MOVE) ? V_BY_VALUE : V_BY_REF;
    Node *params = NULL;
    if (!eat(p, T_OR)) {
        if (!expect(p, T_PIPE)) {
            return leaf(p, start, N_ERROR);
        }
        params = commas(p, T_PIPE, closure_param);
    }
    Node *ret = eat(p, T_ARROW) ? ty(p) : NULL;
    refuse_unit(p, ret);
    // The brace is where the type ends.
    Node *body = ret ? block(p) : action(p);
    if (ret) {
        p->block_end = p->at;
    }
    return MAKE(p, start, CLOSURE, TAG_OF(ASYNCNESS, asyncness), TAG_OF(CAPTURE, capture),
                LIST_OF(PARAMS, params), CHILD_OF(RET, ret), CHILD_OF(BODY, body));
}
static const NodeKind atoms[T_GT + 1] = {
    [T_IDENT] = N_NAME,  [T_BLANK] = N_WILDCARD, [T_INT] = N_INT,
    [T_FLOAT] = N_FLOAT, [T_CHAR] = N_CHAR,      [T_TRUE] = N_TRUE,
    [T_FALSE] = N_FALSE, [T_BREAK] = N_BREAK,    [T_CONTINUE] = N_CONTINUE};
static bool starts(Kind k) {
    switch (k) {
    case T_STR_START:
    case T_BLOCK_START:
    case T_LP:
    case T_LB:
    case T_LC:
    case T_DOT:
    case T_IF:
    case T_MATCH:
    case T_LOOP:
    case T_WHILE:
    case T_FOR:
    case T_UNSAFE:
    case T_WITH:
    case T_COMPTIME:
    case T_PIPE:
    case T_OR:
    case T_MOVE:
    case T_ASYNC:
    case T_EXTERN:
    case T_FN:
    case T_RETURN:
    case T_FAIL:
    case T_MUT:
    case T_DYN:
    case T_MINUS:
    case T_BANG:
    case T_STAR:
    case T_AMP:
    case T_AND:
        return true;
    default:
        return atoms[k] != N_FILE;
    }
}
static Node *primary(Parser *p) {
    const Token *start = p->at;
    const Kind k = peek(p);
    if (p->naming != PLAIN_PATTERN && k == T_IDENT && (arg_end(p) || nth(p, 1) == T_PIPE) &&
        !at_word(p, "None")) {
        return new_name(p, p->naming, bump(p));
    }
    if (atoms[k] != N_FILE) {
        bump(p);
        return leaf(p, start, atoms[k]);
    }
    switch (k) {
    case T_STR_START:
    case T_BLOCK_START:
        return string_literal(p);
    case T_LC:
        return block(p);
    case T_IF:
        return conditional(p, STATEMENTS);
    case T_FOR:
        return for_loop(p, STATEMENTS);
    case T_COMPTIME:
        return comptime(p, STATEMENTS);
    case T_MATCH:
        return match_expression(p, arm);
    case T_EXTERN: {
        bump(p);
        if (!expect(p, T_FN)) {
            return leaf(p, start, N_ERROR);
        }
        Node *params = expect(p, T_LP) ? commas(p, T_RP, ty) : NULL;
        Node *ret = fn_type_result(p);
        return MAKE(p, start, EXTERN_FN_TYPE, LIST_OF(PARAMS, params), CHILD_OF(RET, ret));
    }
    case T_FN:
    case T_ASYNC:
    case T_PIPE:
    case T_OR:
    case T_MOVE:
        return function_expression(p);
    case T_DOT:
        if (nth(p, 1) == T_IDENT) {
            bump(p);
            const Token *id = bump(p);
            return MAKE(p, start, VARIANT_NAME, TOKEN_OF(NAME, id));
        }
        break;
    case T_LP: {
        bump(p);
        if (eat(p, T_RP)) {
            return leaf(p, start, N_UNIT);
        }
        Node *fields = commas(p, T_RP, argument);
        if (fields && !fields->next && fields->kind != N_LABELED && fields->kind != N_REST) {
            if (last_comma(p)) {
                problem(p, p->at - 2, ERR_COMMA_IN_PARENS);
            } else if (fields->kind == N_PAREN) {
                problem(p, start, ERR_NEEDLESS_PARENS);
            }
            return MAKE(p, start, PAREN, CHILD_OF(INNER, fields));
        }
        return MAKE(p, start, TUPLE, LIST_OF(FIELDS, fields));
    }
    case T_LB: {
        bump(p);
        Node *items = commas(p, T_RB, expression);
        return MAKE(p, start, ARRAY, LIST_OF(ITEMS, items));
    }
    case T_WHILE:
    case T_LOOP:
    case T_UNSAFE: {
        bump(p);
        Node *test = k == T_WHILE ? condition(p) : NULL;
        if (test && test->kind == N_TRUE) {
            problem(p, start, ERR_WHILE_TRUE);
        }
        Node *body = block(p);
        if (k == T_WHILE) {
            return MAKE(p, start, WHILE, CHILD_OF(CONDITION, test), CHILD_OF(BODY, body));
        }
        if (k == T_LOOP) {
            return MAKE(p, start, LOOP, CHILD_OF(BODY, body));
        }
        return MAKE(p, start, UNSAFE, CHILD_OF(BODY, body));
    }
    case T_WITH: {
        bump(p);
        Node *effect = ty(p);
        expect(p, T_EQ);
        Node *value = head(p);
        Node *body = block(p);
        return MAKE(p, start, WITH, CHILD_OF(EFFECT, effect), CHILD_OF(VALUE, value),
                    CHILD_OF(BODY, body));
    }
    case T_RETURN:
    case T_FAIL: {
        bump(p);
        Node *value = k == T_FAIL || starts(peek(p)) ? binary(p, FALLBACK) : NULL;
        if (k == T_FAIL) {
            return MAKE(p, start, FAIL, CHILD_OF(VALUE, value));
        }
        return MAKE(p, start, RETURN, CHILD_OF(VALUE, value));
    }
    case T_MUT:
    case T_LET: {
        if (p->naming == PLAIN_PATTERN) {
            if (k == T_LET) {
                break;
            }
            bump(p);
            const Token *id = name(p);
            return id ? MAKE(p, start, MUT_BIND, TOKEN_OF(NAME, id)) : leaf(p, start, N_ERROR);
        }
        const Naming naming = take_word(p);
        if (!enter(p)) {
            return leaf(p, p->at, N_ERROR);
        }
        Node *value = covered(p, start, naming, postfix);
        --p->depth;
        return value ? value : leaf(p, start, N_ERROR);
    }
    default:
        break;
    }
    expected(p, EXPECT_EXPRESSION, T_EOF);
    return leaf(p, start, N_ERROR);
}
