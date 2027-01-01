#include "member_constant.h"
#include "checker.h"
#include "generics.h"
#include "path.h"
#include "record.h"
#include "refusals.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/method.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/type_pair.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type_name.h"
#include "when.h"
#include <string.h>

static bool builtin_owner(Type a, const Function *f) {
    const Type b = f->owner;
    if (f->numbers != LI_NONE) {
        return provided(f->numbers, a);
    }
    if (a.kind != b.kind) {
        return false;
    }
    return element_if_any(b) || same_type(a, b);
}

Function *associated_item(const Checked *checked, Type type, const char *name) {
    const Record *record = record_if_any(type);
    const bool nominal = record && record->item;
    Function *head = nominal ? record->item->value.record->methods : checked->builtin_methods;
    for (Function *f = head; f; f = f->next_method) {
        if (!nominal && !builtin_owner(type, f)) {
            continue;
        }
        const Token *at = token_of(f->node, R_NAME);
        if (equals(spelling(f->module->syntax, at), name)) {
            return f;
        }
    }
    return NULL;
}

Function *number_item(const Checked *checked, Lang numbers, const char *name) {
    for (Function *f = checked->builtin_methods; f; f = f->next_method) {
        const bool meets =
            f->numbers != LI_NONE &&
            (f->numbers == numbers || f->numbers == LI_NUMBER || numbers == LI_NUMBER);
        if (meets && equals(spelling(f->module->syntax, token_of(f->node, R_NAME)), name)) {
            return f;
        }
    }
    return NULL;
}

bool accepts_owner(Checker *c, const Token *id, const Function *f, Type owner, Generics g) {
    const Type expected = substitute(c->arena, g, f->owner);
    if (equate(c->arena, expected, owner)) {
        return true;
    }
    const char *name = token_text(c->syntax, id);
    const TypePair pair = type_pair(c->arena, c->checked, f->owner, resolve_type(c->arena, owner));
    const Problem problem = {.span = id->span,
                             .text = COMBINE(c->arena, "`", name, "` is declared for ", pair.first,
                                             ", not for ", pair.second)};
    const Note declared =
        note_at(f->module->syntax, token_of(f->node, R_NAME)->span, "declared here");
    diagnose(c->syntax, with_pair_note(c->arena, with_note(c->arena, problem, declared), &pair));
    return false;
}

// Whether `f`, a constant of the type `owner`, may be named by `n`, which leaves no argument of
// `owner` out that nothing states.
bool member_owner(Checker *c, const Node *n, const Function *f, Type *owner) {
    check_visibility(c->module, token_of(n, R_NAME), f->module, f->node, token_of(f->node, R_NAME));
    check_available(c->module, token_of(n, R_NAME), f->module, f->node);
    const Node *base = required(n, R_BASE);
    const Item *type = record_if_any(*owner) ? named_record(*owner)->item : NULL;
    if (type && record_if_any(*owner) == type->value.record &&
        (base->kind == N_GENERIC || (named_record(*owner)->generics.count &&
                                     !equals(spelling(c->syntax, base->first), "Self")))) {
        *owner = infer_instance(c, base, type->value.record);
        return owner->kind != UNKNOWN;
    }
    return true;
}

// `f`, a constant of the type `owner`, as an argument of a type, which none is that is computed for
// the arguments of its block.
static Constant *member_argument(Checker *c, const Node *n, const Function *f, Type owner) {
    if (!member_owner(c, n, f, &owner)) {
        return NULL;
    }
    const Token *id = token_of(n, R_NAME);
    Generics g = fresh_arguments(c->arena, f->generics);
    infer(g, f->owner, owner);
    if (!complete_arguments(c, required(n, R_BASE), g) || !accepts_owner(c, id, f, owner, g)) {
        return NULL;
    }
    if (g.count) {
        diagnose(c->syntax,
                 with_note(
                     c->syntax->arena,
                     (Problem){.span = id->span,
                               .text = "this is computed for the arguments of its `impl` "
                                       "block, so it is no argument of a type"},
                     note_at(f->module->syntax, token_of(f->node, R_NAME)->span, "declared here")));
        return NULL;
    }
    return f->constant;
}

MemberConstant member_constant(Checker *c, const Node *n) {
    const Node *base = required(n, R_BASE);
    const Node *head = base->kind == N_GENERIC ? required(base, R_BASE) : base;
    if (head->kind != N_NAME && head->kind != N_FIELD) {
        return (MemberConstant){0};
    }
    const ItemPath path = read_path(c, head);
    if (path.kind == PATH_BODY) {
        return (MemberConstant){0};
    }
    const char *name = token_text(c->syntax, head->first);
    Type owner = primitive(name);
    if (head->kind == N_NAME && !strcmp(name, "Self") && c->function) {
        owner = c->function->owner;
    } else if (owner.kind == UNKNOWN) {
        if (path.kind != PATH_ITEM) {
            return (MemberConstant){0};
        }
        const Item *item = item_at_path(c->module, head, path);
        if (item->node->kind == N_EFFECT) {
            const Token *id = token_of(n, R_NAME);
            Function *value = named_method(item->value.trait->functions, token_text(c->syntax, id));
            return (MemberConstant){.kind = EFFECT_OWNER, .member = value};
        }
        if (type_name(item)) {
            owner = named_type(c, item, base);
        } else if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
            const bool indirect = c->indirect;
            c->indirect = true;
            owner = declared_type(c, item);
            c->indirect = indirect;
        }
    }
    if ((!record_if_any(owner) || !named_record(owner)->item) && owner.kind != SIGNED &&
        owner.kind != UNSIGNED) {
        return (MemberConstant){0};
    }
    const Token *id = token_of(n, R_NAME);
    const char *member = token_text(c->syntax, id);
    return (MemberConstant){
        .kind = TYPE_OWNER, .owner = owner, .member = associated_item(c->checked, owner, member)};
}

void no_member_constant(Checker *c, const Node *n, const char *owner) {
    const Token *id = token_of(n, R_NAME);
    diagnose(c->syntax,
             (Problem){.span = id->span,
                       .text = COMBINE(c->arena, "`", owner, "` has no `comptime` value `",
                                       token_text(c->syntax, id), "`")});
}

// Tells of `n`, which stands after a type or an effect that has no such constant: whether it does.
bool refuse_member(Checker *c, const Node *n, const MemberConstant *found) {
    if (found->member && found->member->node->kind == N_COMPTIME_LET) {
        // A name for a type, which is told of where it is declared.
        const Node *declared = found->member->node;
        check_visibility(c->module, token_of(n, R_NAME), found->member->module, declared,
                         token_of(declared, R_NAME));
        return true;
    }
    if (found->kind == NO_OWNER ||
        (found->kind == TYPE_OWNER && found->owner.kind != STRUCT_TYPE)) {
        return false;
    }
    if (found->kind == EFFECT_OWNER) {
        not_a_value(c, required(n, R_BASE));
    } else {
        no_member_constant(c, n, named_record(found->owner)->item->name);
    }
    return true;
}

bool associated_argument(Checker *c, const Node *n, Constant **constant) {
    const MemberConstant found = member_constant(c, n);
    if (found.member && found.member->constant) {
        *constant = member_argument(c, n, found.member, found.owner);
        return true;
    }
    if (refuse_member(c, n, &found)) {
        return true;
    }
    if (found.kind == TYPE_OWNER && found.owner.kind == ENUM_TYPE) {
        // No variant is an argument.
        no_member_constant(c, n, named_record(found.owner)->item->name);
        return true;
    }
    return false;
}
