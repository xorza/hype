#include "known.h"
#include <string.h>

static bool half_number(Text word) {
    if (equals(word, "f16")) {
        return true;
    }
    return word.length > 4 && word.data[0] >= '0' && word.data[0] <= '9' &&
           !(word.data[0] == '0' && word.data[1] == 'x') &&
           !memcmp(word.data + word.length - 4, "_f16", 4);
}

bool omitted(const Syntax *s) {
    bool external = false;
    for (size_t i = 0; i + 1 < s->count; ++i) {
        const Token *token = &s->tokens[i];
        const Kind next = token[1].kind;
        switch (token->kind) {
        case T_ASYNC:
        case T_AWAIT:
            return true;
        case T_EXTERN:
            if (next == T_STR_START || next == T_LET || next == T_MUT) {
                return true;
            }
            if (next == T_FN) {
                if (token[2].kind == T_LP) {
                    return true;
                }
                external = true;
            }
            break;
        case T_LC:
            if (external) {
                return true;
            }
            break;
        case T_NL:
            external = false;
            break;
        case T_AT:
            if (next == T_IDENT && equals(spelling(s, token + 1), "cases")) {
                return true;
            }
            break;
        case T_INT:
        case T_FLOAT:
        case T_IDENT: {
            const Text word = spelling(s, token);
            if (half_number(word)) {
                return true;
            }
            if ((next == T_STR_START || next == T_BLOCK_START) && (!i || token[-1].kind == T_NL) &&
                equals(word, "bench")) {
                return true;
            }
            break;
        }
        default:
            break;
        }
    }
    return false;
}

// An impl for f16 lives beside the trait the bootstrap needs. Blanking its
// bytes leaves the positions of the other items unchanged.
void blank_halves(Syntax *s) {
    size_t depth = 0, start = SIZE_MAX;
    bool half = false;
    char *known = NULL;
    const Text source = s->file.text;
    for (size_t i = 0; i + 1 < s->count; ++i) {
        const Token *token = &s->tokens[i];
        if (!depth && token->kind == T_IMPL) {
            start = token->span.start;
            half = false;
        } else if (!depth && token->kind == T_FOR && start != SIZE_MAX &&
                   token[1].kind == T_IDENT) {
            half = half_number(spelling(s, token + 1));
        } else if (token->kind == T_LC) {
            ++depth;
        } else if (token->kind == T_RC) {
            if (depth) {
                --depth;
                if (depth) {
                    continue;
                }
            }
            if (half) {
                if (!known) {
                    known = NEW(s->arena, char, source.length);
                    memcpy(known, source.data, source.length);
                }
                for (size_t j = start; j < token->span.end; ++j) {
                    if (known[j] != '\n') {
                        known[j] = ' ';
                    }
                }
            }
            start = SIZE_MAX;
            half = false;
        }
    }
    if (known) {
        *s = (Syntax){.arena = s->arena, .file = s->file};
        s->file.text.data = known;
        lex(s);
    }
}

ModuleList module_list(Package *package) {
    return (ModuleList){
        .package = package, .tail = &package->modules, .skipped = &package->omitted};
}

static bool below_omitted(const Package *package, const char *name) {
    if (!strchr(name, '/')) {
        return false;
    }
    for (const Omitted *file = package->omitted; file; file = file->next) {
        const size_t length = strlen(file->name);
        if (!strncmp(name, file->name, length) && name[length] == '/') {
            return true;
        }
    }
    return false;
}

void known_module(ModuleList *list, Syntax syntax, const char *name) {
    const Text source = syntax.file.text;
    if (!below_omitted(list->package, name)) {
        const ArenaMark mark = arena_mark(syntax.arena);
        lex(&syntax);
        blank_halves(&syntax);
        if (!omitted(&syntax)) {
            list->tail = module_add(list->tail, syntax, name, source);
            return;
        }
        arena_rewind(syntax.arena, mark);
    }
    Omitted *file = NEW(syntax.arena, Omitted, 1);
    *file = (Omitted){.name = name, .path = syntax.file.path, .source = source};
    *list->skipped = file;
    list->skipped = &file->next;
}
