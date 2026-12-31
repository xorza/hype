#include "imports.h"
#include "abi.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "data.h"
#include "elf.h"
#include "image.h"
#include "macho.h"
#include "pe.h"
#include "reach.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/types/dynamic.h"
#include "sema/types/layout.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "target/platform.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

const char *library_file(Target target, const char *library) {
    const char *slash = strrchr(library, '/');
    return target.libc == MUSL && slash && memchr(library, '$', (size_t)(slash - library))
               ? slash + 1
               : library;
}
static void quote(Buffer *out, const char *name) {
    repeat(out, '`', 1);
    write_string(out, name);
    repeat(out, '`', 1);
}
static void conflict(Program *p, const Function *f, const char *library, const Function *other,
                     const char *second) {
    Buffer msg = {.arena = p->arena};
    const bool same = !strcmp(f->name, other->name);
    quote(&msg, f->name);
    write_string(&msg, " is of ");
    quote(&msg, library);
    write_string(&msg, " and ");
    if (!same) {
        quote(&msg, other->name);
        repeat(&msg, ' ', 1);
    }
    write_string(&msg, "of ");
    quote(&msg, second);
    write_string(&msg,
                 same ? ", and Linux looks a name up in every library, so one would run for both"
                      : ", and musl loads one library of a file's name");
    tell_function(p, f, "error", (Text){.data = msg.data, .length = msg.length});
    const char *note = "the other is here";
    tell_function(p, other, "note", (Text){.data = note, .length = strlen(note)});
}
static size_t library_index(Imports *imports, const char *library) {
    size_t i = 0;
    while (i < imports->library_count && strcmp(imports->libraries[i], library) != 0) {
        ++i;
    }
    if (i == imports->library_count) {
        imports->libraries[imports->library_count++] = library;
    }
    return i;
}
bool system_imports(const Checked *checked, const Reached *reached, Imports *api) {
    static const char *const windows[] = {"ExitProcess", "GetStdHandle", "WriteFile"};
    static const char *const mac[] = {"exit", "write", "_exit"};
    static const char *const linux_start[] = {"__libc_start_main"};
    Program *p = checked->program;
    Arena *arena = p->arena;
    const Os os = p->target.os;
    size_t n = 0;
    for (size_t j = 0; j < reached->count; ++j) {
        if (external_function(reached->queue[j])) {
            ++n;
        }
    }
    if (!n && os == OS_LINUX) {
        return true;
    }
    const char *const *builtins = os == OS_WINDOWS ? windows : os == OS_MACOS ? mac : linux_start;
    const size_t count = os == OS_WINDOWS ? sizeof(windows) / sizeof(*windows)
                         : os == OS_MACOS ? sizeof(mac) / sizeof(*mac)
                                          : 1;
    const char *system = os == OS_WINDOWS ? "kernel32.dll"
                         : os == OS_MACOS ? "/usr/lib/libSystem.B.dylib"
                                          : "libc.so.6";
    *api = (Imports){.names = (const char **)NEW(arena, const char *, count + n),
                     .libraries = (const char **)NEW(arena, const char *, 1 + n),
                     .library = NEW(arena, size_t, count + n),
                     .by_index = unplaced(arena, checked->count),
                     .count = count};
    const Function **origins = (const Function **)NEW(arena, const Function *, count + n);
    for (size_t i = 0; i < count; ++i) {
        api->names[i] = builtins[i];
        api->library[i] = library_index(api, system);
        origins[i] = NULL;
    }
    for (size_t j = 0; j < reached->count; ++j) {
        const Function *f = reached->queue[j];
        if (!external_function(f)) {
            continue;
        }
        const Token *at = token_of(f->node, R_LIBRARY);
        if (!at && os == OS_LINUX) {
            refuse_function(
                p, f,
                "an external function names its library on Linux, as `extern \"libc.so.6\"`, and `",
                f->name, "` names none");
            return false;
        }
        const char *library = at ? token_text(f->module->syntax, at) : system;
        const size_t id = library_index(api, library);
        size_t i = 0;
        for (; i < api->count; ++i) {
            const bool same = !strcmp(api->names[i], f->name);
            if (api->library[i] == id) {
                if (same) {
                    break;
                }
            } else if (os == OS_LINUX && origins[i]) {
                const char *prior = api->libraries[api->library[i]];
                if (same ||
                    !strcmp(library_file(p->target, prior), library_file(p->target, library))) {
                    conflict(p, f, library, origins[i], prior);
                    return false;
                }
            }
        }
        if (i == api->count) {
            api->names[i] = f->name;
            api->library[i] = id;
            origins[i] = f;
            ++api->count;
        }
        api->by_index[f->index] = i;
    }
    return true;
}
