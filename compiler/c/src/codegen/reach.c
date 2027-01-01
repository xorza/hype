#include "reach.h"
#include "abi.h"
#include "image.h"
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
// What of `core` is called where no package has the other.
static Lang core_item(Intrinsic op) {
    switch (op) {
    case HEAP_ALLOC:
        return LI_CORE_ALLOC;
    case HEAP_FREE:
        return LI_CORE_FREE;
    case LOCK:
        return LI_CORE_LOCK;
    case UNLOCK:
        return LI_CORE_UNLOCK;
    default:
        return LI_NONE;
    }
}
const Function *runtime_function(const Checked *checked, Intrinsic op) {
    const Function *runtime = language_function(checked, runtime_item(op));
    return runtime ? runtime : language_function(checked, core_item(op));
}

void tell_function(Program *p, const Function *of, const char *level, Text message) {
    const Token *at = of->enclosing ? of->node->first : token_of(of->node, R_NAME);
    render(&of->module->syntax->file, at->span, level, message, &p->diagnostics);
}
void refuse_function(Program *p, const Function *of, const char *before, const char *name,
                     const char *after) {
    const char *text = COMBINE(p->arena, before, name, after);
    const Text message = {.data = text, .length = strlen(text)};
    tell_function(p, of, "error", message);
}
static bool supported_call(const Checked *checked, const Function *caller, Intrinsic op) {
    Program *p = checked->program;
    if ((op == SYSCALL || op == CLONE || op == CLONE_CHILD || op == SIGNAL_RETURN) &&
        p->target.os != OS_LINUX) {
        refuse_function(p, caller, "`", caller->qualified,
                        p->target.os == OS_MACOS
                            ? "` makes a system call, which an executable for macOS "
                              "asks through its library"
                            : "` makes a system call, which an executable for "
                              "Windows asks through its library");
        return false;
    }
    if (op == THREAD_ENTRY && p->target.os == OS_LINUX &&
        caller != language_function(checked, LI_START_LINKED_THREAD) &&
        caller != language_function(checked, LI_WAIT_LINKED_THREAD)) {
        refuse_function(
            p, caller, "`", caller->qualified,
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
bool reachable_functions(const Checked *checked, Reached *reached, Runtime mode) {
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
        const Function *runtime = runtime_function(checked, op_kind);
        // The backend writes the text of a panic where no package does.
        if (runtime_item(op_kind) != LI_NONE && (runtime || op_kind != PANIC_TEXT)) {
            if (!runtime && !checked->entry_holds_std) {
                refuse_function(
                    checked->program, checked->entry, "`", queue[i]->name,
                    COMBINE(checked->program->arena, "`, which `", checked->entry->name,
                            "` comes to call, is given by `std`, which no package of the program "
                            "asks for: `dependencies: (std: Compiler)` in its manifest does"));
                return false;
            }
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
            refuse_function(checked->program, queue[i], "`", queue[i]->qualified,
                            "` holds 16 MiB of locals or more");
            return false;
        }
        for (const BasicBlock *b = mir ? mir->blocks : NULL; b; b = b->next) {
            for (const Instruction *op = b->first; op; op = op->next) {
                if (op->kind == SHADER_REF) {
                    refuse_function(checked->program, queue[i], "`", queue[i]->qualified,
                                    "` names a shader, which `hype` writes and this compiler, "
                                    "which builds that, does not");
                    return false;
                }
                const VTable *table = op->kind == ERASE_TYPE ? op->data.erased.table : NULL;
                // What tells of a check that fails in the place of the function's caller.
                const Function *tell = op->kind == ASSERT_VALUE && op->arg_count > 1
                                           ? language_function(checked, LI_CHECK_FAILED_AT)
                                           : NULL;
                // `reach_program` makes it for each body that is reached.
                assert(table || op->kind != ERASE_TYPE);
                if (!table && !tell && op->kind != FUNCTION_REF &&
                    (op->kind != INVOKE || op->data.call.kind != CALL_DIRECT)) {
                    continue;
                }
                const size_t end = table ? table->count : 1;
                for (size_t k = table ? first_method(checked) : 0; k < end; k++) {
                    const Function *called = tell                       ? tell
                                             : table                    ? table->methods[k]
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
                                    refuse_function(
                                        checked->program, called, "an executable's `", called->name,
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
