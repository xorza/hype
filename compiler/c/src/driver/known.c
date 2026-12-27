#include "known.h"
#include <string.h>

bool omitted(const Syntax *s) {
    for (size_t i = 0; i < s->count; ++i) {
        const Kind kind = s->tokens[i].kind;
        if (kind == T_ASYNC || kind == T_AWAIT) {
            return true;
        }
    }
    return false;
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
