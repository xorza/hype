#include "embed.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/unify.h"
#include "sema/value/literal.h"
#include "source/text.h"
#include "syntax/node.h"

// Where the path is written, or `n` where none is.
static const Node *path_node(const Node *n) {
    const Node *of = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    return of->kind == N_GENERIC ? required(of, R_ARGS) : n;
}

void check_embedded(Checker *c, const Node *n, const Function *f) {
    if (f->intrinsic != EMBED_BYTES && f->intrinsic != EMBED_TEXT) {
        return;
    }
    const Node *at = path_node(n);
    const Argument *stated = &f->generics.args[0];
    if (!stated->text) {
        // One that is not stated, or wrong, is told of.
        if (stated->symbol && !open_argument(*stated)) {
            check_error(c, at,
                        "the path of a file is known where it is embedded: no parameter stands for "
                        "one");
        }
        return;
    }
    const Asset *asset = asset_at(c->function->package, *stated->text);
    Buffer path = {.arena = c->arena};
    show_text(&path, *stated->text);
    repeat(&path, 0, 1);
    if (!asset) {
        check_error(c, at,
                    COMBINE(c->arena, path.data,
                            " is no file of the package's `assets/`, where a path starts, with a "
                            "`/` between names"));
        return;
    }
    const size_t valid =
        f->intrinsic == EMBED_TEXT ? utf8_length(asset->bytes) : asset->bytes.length;
    if (valid != asset->bytes.length) {
        check_error(c, at,
                    COMBINE(c->arena, path.data, " is no text: from its byte ",
                            numeral(c->arena, valid),
                            " on it is not UTF-8, and `embed_bytes` takes any file"));
    }
}
