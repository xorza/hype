#include "mir.h"
#include <assert.h>
#include <string.h>

Operand project(Arena *arena, Operand base, const Member *field) {
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){field, field->offset + (base.field ? base.field->offset : 0), base.field};
    base.type = field->type;
    base.field = path;
    base.moving = !copyable(field->type);
    return base;
}
size_t add_local(Arena *arena, Mir *m, Type type, const char *name) {
    Local *l = NEW(arena, Local, 1);
    *l = (Local){type, name, m->count++, NULL};
    if (m->last) {
        m->last->next = l;
    } else {
        m->locals = l;
    }
    m->last = l;
    return l->slot;
}
void append_block(Mir *mir, BasicBlock *block) {
    block->id = mir->block_count++;
    block->next = NULL;
    if (mir->end) {
        mir->end->next = block;
    } else {
        mir->blocks = block;
    }
    mir->end = block;
}
void append_instruction(BasicBlock *block, Instruction *i) {
    i->next = NULL;
    if (block->last) {
        block->last->next = i;
    } else {
        block->first = i;
    }
    block->last = i;
}
size_t input_count(const Instruction *i) {
    switch (i->kind) {
    case ASSEMBLE:
        return i->at->type.record->count;
    case INVOKE:
        return i->callee->arity;
    case INTRINSIC:
        return 1 + method_arity(i->at->value.builtin);
    case CALCULATE:
        return i->op == V_NEG || i->op == V_NOT ? 1 : 2;
    case COPY:
    case SWITCH:
        return 1;
    case LIVE:
    case DEAD:
    case DESTROY:
    case GOTO:
    case RET:
        return 0;
    }
    return 0;
}
Operand input_at(const Instruction *i, size_t index) {
    assert(index < input_count(i));
    if (i->kind == ASSEMBLE || i->kind == INVOKE) {
        return i->args[index];
    }
    return index == 0 ? i->left : index == 1 ? i->right : i->third;
}

size_t word_at(const Mir *mir, size_t slot_index, const Projection *field) {
    return slot_index == SIZE_MAX ? SIZE_MAX
                                  : mir->offsets[slot_index] + (field ? field->offset : 0);
}
static void slot(Buffer *out, size_t index, const Projection *field) {
    if (field) {
        slot(out, index, field->parent);
        repeat(out, '.', 1);
        write_string(out, field->member->name);
        return;
    }
    write_string(out, "_");
    decimal(out, index);
}
static void label(Buffer *out, const BasicBlock *block) {
    write_string(out, "bb");
    decimal(out, block->id);
}
static void value(Buffer *out, Operand op) {
    if (op.moving) {
        write_string(out, "move ");
    }
    if (op.slot != SIZE_MAX) {
        slot(out, op.slot, op.field);
        return;
    }
    show_literal(out, op.type, op.value);
    if (op.type.kind == FLOAT || op.type.kind == SIGNED || op.type.kind == UNSIGNED) {
        write_string(out, "_");
        write_string(out, op.type.name);
    }
}
static void instruction(Buffer *out, const Instruction *i) {
    if (i->kind >= COPY && i->kind <= INVOKE && i->dest != SIZE_MAX) {
        slot(out, i->dest, i->field);
        write_string(out, " = ");
    }
    switch (i->kind) {
    case LIVE:
    case DEAD:
        write_string(out, i->kind == LIVE ? "StorageLive(" : "StorageDead(");
        slot(out, i->dest, i->field);
        write_string(out, ")");
        break;
    case COPY:
        value(out, i->left);
        break;
    case ASSEMBLE: {
        const Record *tuple = i->at->type.record;
        if (i->at->type.kind == STRUCT_TYPE) {
            write_string(out, i->at->type.name);
        }
        repeat(out, '(', 1);
        for (size_t j = 0; j < tuple->count; j++) {
            if (j) {
                write_string(out, ", ");
            }
            write_string(out, tuple->members[j].name);
            write_string(out, ": ");
            value(out, i->args[j]);
        }
        repeat(out, ')', 1);
        break;
    }
    case CALCULATE:
        write_string(out, op_name(i->op));
        write_string(out, "(");
        value(out, i->left);
        if (i->op != V_NEG && i->op != V_NOT) {
            write_string(out, ", ");
            value(out, i->right);
        }
        write_string(out, ")");
        break;
    case INTRINSIC: {
        const Builtin op = i->at->value.builtin;
        write_string(out, builtin_name(op));
        repeat(out, '(', 1);
        value(out, i->left);
        if (op == EXACT || op == WRAPPING) {
            write_string(out, " to ");
            write_string(out, i->at->type.name);
        } else if (method_arity(op)) {
            write_string(out, ", ");
            value(out, i->right);
            if (method_arity(op) == 2) {
                write_string(out, ", ");
                value(out, i->third);
            }
        }
        repeat(out, ')', 1);
        break;
    }
    case INVOKE:
        write_string(out, "call ");
        write_string(out, i->callee->qualified);
        write_string(out, "(");
        for (size_t a = 0; a < i->callee->arity; a++) {
            if (a) {
                write_string(out, ", ");
            }
            value(out, i->args[a]);
        }
        write_string(out, ") -> ");
        label(out, i->target);
        break;
    case DESTROY:
        write_string(out, "drop ");
        slot(out, i->dest, i->field);
        write_string(out, " -> ");
        label(out, i->target);
        break;
    case GOTO:
        write_string(out, "goto ");
        label(out, i->target);
        break;
    case SWITCH:
        write_string(out, "switch ");
        value(out, i->left);
        write_string(out, " [0: ");
        label(out, i->target);
        write_string(out, ", else: ");
        label(out, i->other);
        write_string(out, "]");
        break;
    case RET:
        write_string(out, "return");
        break;
    }
    write_string(out, "\n");
}
void dump_mir(const Checked *checked, Buffer *out) {
    for (const Function *f = checked->functions; f; f = f->next) {
        if (!f->mir || (!f->package->built && f->package == checked->program->core)) {
            continue;
        }
        write_string(out, f->qualified);
        write_string(out, "\n");
        for (const Local *l = f->mir->locals; l; l = l->next) {
            write_string(out, "    ");
            slot(out, l->slot, NULL);
            write_string(out, ": ");
            write_string(out, l->type.name);
            if (l->name) {
                write_string(out, " ");
                write_string(out, l->name);
            }
            write_string(out, "\n");
        }
        for (const BasicBlock *block = f->mir->blocks; block; block = block->next) {
            label(out, block);
            write_string(out, ":\n");
            for (const Instruction *i = block->first; i; i = i->next) {
                write_string(out, "    ");
                instruction(out, i);
            }
        }
    }
}

void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap) {
    const Source *file = &f->module->syntax.file;
    const size_t offset = at->node->first->span.start;
    size_t line = 0;
    while (line + 1 < file->count && file->lines[line + 1] <= offset) {
        line++;
    }
    size_t col = 1;
    for (size_t i = file->lines[line]; i < offset; col++) {
        (void)scalar(file->text.data, &i);
    }
    if (!f->package->built) {
        write_string(out, f->package->manifest.name);
        write_string(out, "/");
    }
    write_string(out, "src/");
    write_string(out, f->module->name);
    write_string(out, ".hype:");
    decimal(out, line + 1);
    write_string(out, ":");
    decimal(out, col);
    if (trap == NOT_CHAR) {
        write_string(out, ": panic: number is not a character\n");
    } else if (trap == STACK_FULL) {
        write_string(out, ": error: the interpreter's stack is full: 8 MiB\n");
    } else {
        write_string(out, trap == OVERFLOW ? ": panic: integer overflow\n"
                                           : ": panic: division by zero\n");
    }
}
