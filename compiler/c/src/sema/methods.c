#include "check.h"
#include "instance.h"
#include <string.h>

Function *method_named(Type type, const char *name) {
    if (type.record && type.record->item) {
        for (Function *f = type.record->item->value.record->methods; f; f = f->next_method) {
            const Token *at = token_of(f->node, R_NAME);
            if (equals(spelling(&f->module->syntax, at), name)) {
                return f;
            }
        }
    }
    return NULL;
}

bool has_receiver(const Function *f) {
    return f->owner.name && f->arity && !strcmp(f->params[0].name, "self");
}
void check_receiver(Checker *c, Function *f, const Node *param, size_t index) {
    const Binding *b = &f->params[index];
    if (!f->owner.name || strcmp(b->name, "self") != 0) {
        return;
    }
    const Type ty = reference(b->type) ? *b->type.element : b->type;
    if (index || (ty.kind != UNKNOWN && !same_type(ty, f->owner))) {
        const char *message =
            "`self` is a method's first parameter, and a `Self`, a `&Self` or a `&mut Self`";
        diagnose(c->syntax, (Problem){.span = index ? b->at->span : span_of(required(param, R_TY)),
                                      .text = message});
    }
}
static Function **add(Checker *c, Function **tail, Function *f) {
    *tail = f;
    f->index = c->checked->count++;
    return &f->next;
}
static Function **methods(Checker *c, const Node *block, Function **tail) {
    const Node *trait = child(block, R_IMPLEMENTED);
    if (trait) {
        const Item *item = lookup_item(c->module, trait);
        if (item) {
            check_error(c, trait, "expected a trait");
        }
        return tail;
    }
    const Node *ty = required(block, R_TY);
    c->generics = parameters(c, (Generics){0}, block);
    Type owner = read_type(c, ty);
    if (owner.kind == UNKNOWN) {
        return tail;
    }
    if (owner.kind != STRUCT_TYPE && owner.kind != ENUM_TYPE) {
        check_error(c, ty,
                    combine(c->arena, "`", owner.name,
                            "` takes a method through a trait alone: an `impl` block with no trait "
                            "is for a struct or an enum of its own module"));
        return tail;
    }
    const Item *item = owner.record->item;
    if (c->module != item->module) {
        diagnose(c->syntax,
                 (Problem){.span = span_of(ty),
                           .text = combine(c->arena,
                                           "the functions of a type or an effect are written in "
                                           "the module that declares it, and `",
                                           owner.name, "` is declared in another"),
                           .note_file = &item->module->syntax.file,
                           .note_span = item->at->span,
                           .note = "declared here"});
        return tail;
    }
    Generics used = fresh_arguments(c->arena, c->generics);
    infer(used, owner, owner);
    for (size_t i = 0; i < used.count; ++i) {
        if (used.args[i].type.kind != UNKNOWN) {
            continue;
        }
        const Token *at = token_of(used.params[i]->node, R_NAME);
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = combine(
                               c->arena, "`", copy_text(c->arena, spelling(c->syntax, at)),
                               "` is a parameter of the impl that its header does not name")});
    }
    if (child(block, R_ATTRIBUTES)) {
        check_error(c, ty,
                    "`@lang` marks a block of a built-in type: the functions of a struct, an enum "
                    "or an effect are in a block with no marker");
    }
    Record *record = item->value.record;
    for (const Node *n = child(block, R_ITEMS); n; n = n->next) {
        if (n->kind != N_FN) {
            check_error(c, n,
                        "an `impl` block of no trait holds functions and `comptime` values alone");
            continue;
        }
        const Token *at = token_of(n, R_NAME);
        const char *name = copy_text(c->arena, spelling(c->syntax, at));
        if (tag_of(n, R_LINKAGE) == V_EXTERN) {
            diagnose(
                c->syntax,
                (Problem){.span = at->span,
                          .text = "an `impl` block holds no external function: the function's name "
                                  "is its C symbol, which its type's would not be part of"});
            continue;
        }
        if (!strcmp(name, "drop") || !strcmp(name, "move")) {
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = combine(
                                   c->arena, "`", name,
                                   "` is the language's name, and a program cannot declare it")});
            continue;
        }
        check_name(c->syntax, at, name);
        const Variant *variant = variant_named(record, name);
        if (variant) {
            redeclared(c->syntax, at, name, variant->at);
            continue;
        }
        const Function *old = method_named(owner, name);
        if (old) {
            redeclared(c->syntax, at, name, token_of(old->node, R_NAME));
            continue;
        }
        Function *f = NEW(c->arena, Function, 1);
        *f = (Function){.name = combine(c->arena, item->name, ".", name),
                        .generics = c->generics,
                        .impl_count = c->generics.count,
                        .package = c->module->scope->package,
                        .module = c->module,
                        .owner = owner,
                        .node = n,
                        .next_method = record->methods};
        record->methods = f;
        tail = add(c, tail, f);
    }
    return tail;
}
void collect_functions(Checker *c) {
    Function **tail = &c->checked->functions;
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = &m->syntax;
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind == N_IMPL) {
                    tail = methods(c, n, tail);
                    c->generics = (Generics){0};
                } else if (n->kind == N_FN) {
                    const char *name =
                        copy_text(c->arena, spelling(c->syntax, token_of(n, R_NAME)));
                    const Item *it = item_named(m, name);
                    if (it && it->node == n) {
                        tail = add(c, tail, it->value.function);
                    }
                }
            }
        }
    }
}
