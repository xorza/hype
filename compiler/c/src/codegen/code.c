#include "code.h"
#include "abi.h"
#include "base/arena.h"
#include "image.h"
#include "imports.h"
#include "reach.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "source/text.h"

Code code_for(Buffer *out, const Link *link, Sites sites) {
    const Checked *checked = link->checked;
    return (Code){.out = out,
                  .link = link,
                  .sites = sites,
                  .entries = unplaced(out->arena, checked->count),
                  .panic_lock = language_function(checked, LI_RUNTIME_PANIC_LOCK),
                  .message = {.arena = out->arena}};
}
void begin_function(Code *c, const Function *f) {
    c->function = f;
    c->entries[f->index] = c->out->length;
    c->blocks = f->mir ? unplaced(c->out->arena, f->mir->block_count) : NULL;
    c->callback = NULL;
    if (f->mir && c_function(f)) {
        CCall *callback = NEW(c->out->arena, CCall, 1);
        *callback = c_call(c->out->arena, code_target(c), f, NULL, f->arity);
        c->callback = callback;
    }
}
void end_functions(const Code *c) {
    if (started_by_libc(c)) {
        linked_entries(c->link->checked, c->entries, c->link->reachable);
    }
}
bool given_by_address(const Function *f, size_t param) {
    const Type type = f->params[param].type;
    return indirect(type) || (!param && f->enclosing && !reference(type));
}
Operand passed_argument(const Instruction *call, size_t index) {
    Operand arg = call->args[index];
    if (!index && call_by_table(call)) {
        arg.type = primitive("usize");
    }
    return arg;
}
const size_t *import_slot(const Code *c, const Function *f) {
    return &c->sites.imports[import_index(&c->link->imports, f)];
}
const Function *lock_before(const Code *c, Trap trap) {
    return trap == FINISH_PANIC ? NULL : c->panic_lock;
}
bool told_by_call(const Code *c, const Instruction *check, Instruction *call) {
    const Item *item = c->link->checked->lang.items[LI_CHECK_FAILED_AT];
    if (check->arg_count < 2 || !item) {
        // Where the library has none, the check names its own line.
        return false;
    }
    Function *tell = item->value.function;
    Operand *args = NEW(c->out->arena, Operand, 2);
    args[0] = (Operand){.type = check->args[1].type, .slot = c->function->arity};
    args[1] = check->args[1];
    *call = (Instruction){.kind = INVOKE,
                          .at = check->at,
                          .type = tell->result,
                          .dest = SIZE_MAX,
                          .args = args,
                          .arg_count = 2,
                          .target = check->target,
                          .data.call.callee = tell};
    return true;
}
Text panic_line(Code *c, const Instruction *i, Trap trap) {
    c->message.length = 0;
    trap_text(&c->message, c->function, i->at, trap);
    return (Text){.data = c->message.data, .length = c->message.length};
}
void tell_no_code(const Code *c, const Function *f) {
    Buffer *error = &c->link->checked->program->diagnostics;
    write_string(error, "error: no native implementation for `");
    write_string(error, f->name);
    write_string(error, "`\n");
}
