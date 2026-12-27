#include "image.h"
#include "base/bytes.h"
#include "sema/resolve/scope.h"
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
    return (Offsets){offsets, count};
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
    default:
        return LI_NONE;
    }
}
const Function *runtime_function(const Checked *checked, Intrinsic op) {
    return language_function(checked, runtime_item(op));
}
Imports system_imports(const Checked *checked, const bool *reachable, const char *const *builtins,
                       size_t count) {
    Arena *arena = checked->program->arena;
    const char **names = (const char **)NEW(arena, const char *, checked->count + count);
    for (size_t i = 0; i < count; i++) {
        names[i] = builtins[i];
    }
    size_t *by_index = NEW(arena, size_t, checked->count);
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!reachable[f->index] || !external_function(f)) {
            continue;
        }
        size_t index = 0;
        while (index < count && strcmp(names[index], f->name) != 0) {
            index++;
        }
        if (index == count) {
            names[count++] = f->name;
        }
        by_index[f->index] = index;
    }
    return (Imports){names, count, by_index};
}
// Tells what a program is no executable for, at the name of the function it is about.
static void refuse(Program *p, const Function *of, const char *before, const char *name,
                   const char *after) {
    const char *text = combine(p->arena, before, name, after);
    const Text message = {text, strlen(text)};
    const Token *at = of->enclosing ? of->node->first : token_of(of->node, R_NAME);
    render(&of->module->syntax->file, at->span, "error", message, &p->diagnostics);
}
static bool supported_call(Program *p, const Function *caller, Intrinsic op) {
    if ((op == SYSCALL || op == CLONE || op == CLONE_CHILD) && p->target.os != OS_LINUX) {
        refuse(p, caller, "`", caller->qualified,
               p->target.os == OS_MACOS ? "` makes a system call, which an executable for macOS "
                                          "asks through its library"
                                        : "` makes a system call, which an executable for "
                                          "Windows asks through its library");
        return false;
    }
    if (op == THREAD_ENTRY && p->target.os == OS_LINUX) {
        refuse(p, caller, "`", caller->qualified,
               "` asks for `thread_entry`, and Linux starts a thread by a system call that takes "
               "no function");
        return false;
    }
    return true;
}
static const bool *reachable_functions(const Checked *checked) {
    Arena *arena = checked->program->arena;
    bool *seen = NEW(arena, bool, checked->count);
    memset(seen, 0, checked->count * sizeof(*seen));
    const Function **queue = (const Function **)NEW(arena, const Function *, checked->count);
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
                return NULL;
            }
            if (!seen[runtime->index]) {
                queue[count++] = runtime;
                seen[runtime->index] = true;
            }
        }
        const Mir *mir = queue[i]->mir;
        if (mir && mir->frame_size >= (size_t)16 * 1024 * 1024) {
            refuse(checked->program, queue[i], "`", queue[i]->qualified,
                   "` holds 16 MiB of locals or more");
            return NULL;
        }
        for (const BasicBlock *b = mir ? mir->blocks : NULL; b; b = b->next) {
            for (const Instruction *op = b->first; op; op = op->next) {
                const VTable *table = op->kind == ERASE_TYPE ? op->data.table : NULL;
                if (!table && (op->kind != INVOKE || op->data.call->method_slot)) {
                    continue;
                }
                const size_t end = table ? table->count : 1;
                for (size_t k = table ? first_method(checked) : 0; k < end; k++) {
                    const Function *called = table ? table->methods[k] : op->data.call->callee;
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
                        return NULL;
                    }
                    if (!supported_call(checked->program, queue[i], called->intrinsic)) {
                        return NULL;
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
    return seen;
}

bool executable(const Checked *checked, Buffer *image) {
    Program *p = checked->program;
    const Target t = p->target;
    Buffer *error = &p->diagnostics;
    const bool *reachable = reachable_functions(checked);
    if (!reachable) {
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
    for (const Function *f = checked->functions; f; f = f->next) {
        if (t.os == OS_LINUX && reachable[f->index] && external_function(f)) {
            refuse(p, f,
                   "an external function names its library on Linux, as `extern \"libc.so.6\"`, "
                   "and `",
                   f->name, "` names none");
            return false;
        }
    }
    const ImageData *values = link_data(checked, reachable, t.os == OS_LINUX ? SEGMENT_ALIGN : 0);
    bool ok = false;
    switch (t.os) {
    case OS_WINDOWS:
        ok = pe_executable(checked, reachable, values, image);
        break;
    case OS_MACOS:
        ok = macho_executable(checked, reachable, values, image);
        break;
    case OS_LINUX:
        ok = elf_executable(checked, reachable, values, image);
        break;
    }
    if (!ok && !error->length) {
        write_string(error, "error: the program is too large for one executable\n");
    }
    return ok;
}
