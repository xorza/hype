#include "image.h"
#include "abi.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "data.h"
#include "elf.h"
#include "macho.h"
#include "pe.h"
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

void patch(Buffer *out, size_t at, uint64_t value, size_t bytes) {
    assert(bytes <= sizeof(value));
    assert(at + bytes <= out->length);
    write_bits((unsigned char *)out->data + at, bytes, value);
}
void little(Buffer *out, uint64_t value, size_t bytes) {
    const size_t at = out->length;
    repeat(out, 0, bytes);
    patch(out, at, value, bytes);
}

static int by_offset(const void *a, const void *b) {
    const size_t x = *(const size_t *)a, y = *(const size_t *)b;
    return (x > y) - (x < y);
}
Offsets relocation_offsets(Buffer *image, const Relocation *first, size_t data) {
    size_t count = 0;
    for (const Relocation *r = first; r; r = r->next) {
        count++;
    }
    size_t *offsets = NEW(image->arena, size_t, count);
    size_t j = 0;
    for (const Relocation *r = first; r; r = r->next) {
        offsets[j++] = data + r->offset;
    }
    if (count) {
        qsort(offsets, count, sizeof(size_t), by_offset);
    }
    return (Offsets){.items = offsets, .count = count};
}

const Function *language_function(const Checked *checked, Lang item) {
    const Item *decl = checked->lang.items[item];
    return decl ? decl->value.function : NULL;
}
static Lang runtime_item(Intrinsic op) {
    switch (op) {
    case LOCK:
        return LI_RUNTIME_LOCK;
    case UNLOCK:
        return LI_RUNTIME_UNLOCK;
    case HEAP_ALLOC:
        return LI_RUNTIME_ALLOC;
    case HEAP_FREE:
        return LI_RUNTIME_FREE;
    case COPY_BYTES:
        return LI_RUNTIME_COPY;
    case START_THREAD:
        return LI_RUNTIME_START_THREAD;
    case CLONE:
    case THREAD_ENTRY:
        return LI_RUNTIME_THREAD;
    case CLONE_CHILD:
        return LI_RUNTIME_CHILD;
    case PANIC_TEXT:
        return LI_RUNTIME_PANIC;
    case RANDOM_WORD:
        return LI_RUNTIME_RANDOM;
    case FAULT_ENTRY:
        return LI_RUNTIME_FAULT;
    default:
        return LI_NONE;
    }
}
size_t *unplaced(Arena *arena, size_t count) {
    size_t *places = NEW(arena, size_t, count);
    for (size_t i = 0; i < count; ++i) {
        places[i] = UNPLACED;
    }
    return places;
}
// In every build: an address made of a place that was never set is a wrong program that runs.
size_t placed(size_t at) {
    if (at == UNPLACED) {
        abort();
    }
    return at;
}
const Function *runtime_function(const Checked *checked, Intrinsic op) {
    return language_function(checked, runtime_item(op));
}
typedef struct {
    const Function **queue;
    bool *seen;
    size_t count;
} Reached;

const char *library_file(Target target, const char *library) {
    const char *slash = strrchr(library, '/');
    return target.libc == MUSL && slash && memchr(library, '$', (size_t)(slash - library))
               ? slash + 1
               : library;
}
static void name_message(Program *p, const Function *of, const char *level, Text message) {
    const Token *at = of->enclosing ? of->node->first : token_of(of->node, R_NAME);
    render(&of->module->syntax->file, at->span, level, message, &p->diagnostics);
}
static void refuse(Program *p, const Function *of, const char *before, const char *name,
                   const char *after) {
    const char *text = combine(p->arena, before, name, after);
    const Text message = {.data = text, .length = strlen(text)};
    name_message(p, of, "error", message);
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
    name_message(p, f, "error", (Text){.data = msg.data, .length = msg.length});
    const char *note = "the other is here";
    name_message(p, other, "note", (Text){.data = note, .length = strlen(note)});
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
static bool system_imports(const Checked *checked, const Reached *reached, Imports *api) {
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
            refuse(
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

static bool supported_call(const Checked *checked, const Function *caller, Intrinsic op) {
    Program *p = checked->program;
    if ((op == SYSCALL || op == CLONE || op == CLONE_CHILD || op == SIGNAL_RETURN) &&
        p->target.os != OS_LINUX) {
        refuse(p, caller, "`", caller->qualified,
               p->target.os == OS_MACOS ? "` makes a system call, which an executable for macOS "
                                          "asks through its library"
                                        : "` makes a system call, which an executable for "
                                          "Windows asks through its library");
        return false;
    }
    if (op == THREAD_ENTRY && p->target.os == OS_LINUX &&
        caller != language_function(checked, LI_START_LINKED_THREAD) &&
        caller != language_function(checked, LI_WAIT_LINKED_THREAD)) {
        refuse(p, caller, "`", caller->qualified,
               "` asks for `thread_entry`, and Linux starts a thread by a system call that takes "
               "no function");
        return false;
    }
    return true;
}
static const Lang threads[][2] = {{LI_START_THREAD, LI_START_LINKED_THREAD},
                                  {LI_WAIT_THREAD, LI_WAIT_LINKED_THREAD}};
void linked_entries(const Checked *checked, size_t *entries, const bool *reachable) {
    for (size_t i = 0; i < sizeof(threads) / sizeof(*threads); ++i) {
        const Function *from = language_function(checked, threads[i][0]);
        const Function *to = language_function(checked, threads[i][1]);
        if (from && to && from->index < checked->count && to->index < checked->count &&
            reachable[to->index]) {
            entries[from->index] = entries[to->index];
        }
    }
}
enum { FRAME_BYTES_MAX = 16 * 1024 * 1024 - 1 };
// What a call takes of the stack beside the frame, counted up to the limit.
static size_t passed_bytes(const Program *p, const Instruction *call) {
    if (!foreign_call(call)) {
        // An address or a value for each, the result's address and one to align them.
        return (call->arg_count + 2) * 8;
    }
    for (size_t j = 0; j < call->arg_count; ++j) {
        if (layout_of(call->args[j].type).size > FRAME_BYTES_MAX) {
            return FRAME_BYTES_MAX + 1;
        }
    }
    if (layout_of(call->data.call.callee->result).size > FRAME_BYTES_MAX) {
        return FRAME_BYTES_MAX + 1;
    }
    return foreign_layout(p->arena, p->target, call).frame_size;
}
static bool holds_too_much(const Program *p, const Function *f) {
    size_t held = f->mir->frame_size;
    if (held > FRAME_BYTES_MAX) {
        return true;
    }
    if (c_function(f)) {
        held += c_call(p->arena, p->target, f, NULL, f->arity).frame_size;
    }
    size_t passed = 0;
    for (const BasicBlock *b = f->mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            const size_t bytes = i->kind == INVOKE ? passed_bytes(p, i) : 0;
            passed = bytes > passed ? bytes : passed;
        }
    }
    return held + passed > FRAME_BYTES_MAX;
}
typedef enum { STANDALONE, LINKED } Runtime;
static bool reachable_functions(const Checked *checked, Reached *reached, Runtime mode) {
    bool *seen = reached->seen;
    memset(seen, 0, checked->count * sizeof(*seen));
    const Function **queue = reached->queue;
    size_t count = 1;
    queue[0] = checked->entry;
    seen[checked->entry->index] = true;
    const Lang roots[] = {LI_RUNTIME_START, LI_RUNTIME_PANIC_LOCK};
    for (size_t j = 0; j < sizeof(roots) / sizeof(*roots); j++) {
        const Function *root = language_function(checked, roots[j]);
        if (root && root->index < checked->count && !seen[root->index]) {
            queue[count++] = root;
            seen[root->index] = true;
        }
    }
    for (size_t i = 0; i < count; ++i) {
        const Intrinsic op_kind = queue[i]->intrinsic;
        if (runtime_item(op_kind) != LI_NONE) {
            const Function *runtime = runtime_function(checked, op_kind);
            if (!runtime || runtime->index >= checked->count) {
                Buffer *error = &checked->program->diagnostics;
                write_string(error, "error: an executable's `");
                write_string(error, queue[i]->name);
                write_string(
                    error,
                    "` calls a function of the standard library, which no package declares\n");
                return false;
            }
            if (!seen[runtime->index]) {
                queue[count++] = runtime;
                seen[runtime->index] = true;
            }
        }
        const Mir *mir = queue[i]->mir;
        if (mir && holds_too_much(checked->program, queue[i])) {
            refuse(checked->program, queue[i], "`", queue[i]->qualified,
                   "` holds 16 MiB of locals or more");
            return false;
        }
        for (const BasicBlock *b = mir ? mir->blocks : NULL; b; b = b->next) {
            for (const Instruction *op = b->first; op; op = op->next) {
                const VTable *table = op->kind == ERASE_TYPE ? op->data.erased.table : NULL;
                // `reach_program` makes it for each body that is reached.
                assert(table || op->kind != ERASE_TYPE);
                if (!table && op->kind != FUNCTION_REF &&
                    (op->kind != INVOKE || op->data.call.kind != CALL_DIRECT)) {
                    continue;
                }
                const size_t end = table ? table->count : 1;
                for (size_t k = table ? first_method(checked) : 0; k < end; k++) {
                    const Function *called = table                      ? table->methods[k]
                                             : op->kind == FUNCTION_REF ? op->data.function
                                                                        : op->data.call.callee;
                    if (!called || called->index >= checked->count ||
                        (called->body && !called->mir)) {
                        Buffer *error = &checked->program->diagnostics;
                        write_string(error, "error: `");
                        write_string(error, queue[i]->qualified);
                        write_string(error, "` calls a function with no generated body");
                        if (called && called->qualified) {
                            write_string(error, ": `");
                            write_string(error, called->qualified);
                            write_string(error, "`");
                        }
                        repeat(error, '\n', 1);
                        return false;
                    }
                    if (mode == LINKED) {
                        for (size_t t = 0; t < sizeof(threads) / sizeof(*threads); ++t) {
                            if (called == language_function(checked, threads[t][0])) {
                                const Function *linked = language_function(checked, threads[t][1]);
                                if (!linked || linked->index >= checked->count) {
                                    refuse(checked->program, called, "an executable's `",
                                           called->name,
                                           "` calls a function of the standard library, which no "
                                           "package declares");
                                    return false;
                                }
                                called = linked;
                                break;
                            }
                        }
                    }
                    if (!supported_call(checked, queue[i], called->intrinsic)) {
                        return false;
                    }
                    if (!seen[called->index]) {
                        assert(count < checked->count);
                        seen[called->index] = true;
                        queue[count++] = called;
                    }
                }
            }
        }
    }
    reached->count = count;
    return true;
}

bool executable(const Checked *checked, Buffer *image) {
    Program *p = checked->program;
    const Target t = p->target;
    Buffer *error = &p->diagnostics;
    Reached reached = {.seen = NEW(p->arena, bool, checked->count),
                       .queue = (const Function **)NEW(p->arena, const Function *, checked->count)};
    if (!reachable_functions(checked, &reached, STANDALONE)) {
        return false;
    }
    if ((t.os == OS_MACOS && t.arch != ARCH_AARCH64) ||
        (t.os == OS_WINDOWS && t.arch != ARCH_X86_64)) {
        write_string(error, "error: no code is generated for `");
        write_string(error, target_arch_name(t.arch));
        write_string(error, "-");
        write_string(error, target_os_name(t.os));
        write_string(error, "` yet\n");
        return false;
    }
    if (t.os == OS_LINUX) {
        for (size_t i = 0; i < reached.count; ++i) {
            if (external_function(reached.queue[i])) {
                if (!reachable_functions(checked, &reached, LINKED)) {
                    return false;
                }
                break;
            }
        }
    }
    Link link = {.checked = checked, .reachable = reached.seen};
    if (!system_imports(checked, &reached, &link.imports)) {
        return false;
    }
    link.values = link_data(checked, reached.seen, t.os == OS_LINUX ? SEGMENT_ALIGN : 0);
    bool ok = false;
    switch (t.os) {
    case OS_WINDOWS:
        ok = pe_executable(&link, image);
        break;
    case OS_MACOS:
        ok = macho_executable(&link, image);
        break;
    case OS_LINUX:
        ok = elf_executable(&link, image);
        break;
    }
    if (!ok && !error->length) {
        write_string(error, "error: the program is too large for one executable\n");
    }
    return ok;
}
