#include "dump.h"
#include "base/arena.h"
#include "constants.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/regions.h"
#include "sema/types/solve.h"
#include "sema/value/builtin.h"
#include "sema/value/literal.h"
#include "source/text.h"
#include "syntax/node.h"

static void slot(Buffer *out, size_t index, const Projection *field) {
    if (field) {
        const bool parens = field->parent && field->parent->kind == DEREF_PATH;
        const Variant *variant = field->kind == FIELD_PATH ? field->step.member->variant : NULL;
        if (variant) {
            repeat(out, '(', 1);
        }
        if (field->kind == DEREF_PATH) {
            repeat(out, '*', 1);
        }
        if (parens) {
            repeat(out, '(', 1);
        }
        slot(out, index, field->parent);
        if (parens) {
            repeat(out, ')', 1);
        }
        if (variant) {
            write_string(out, " as ");
            write_string(out, variant->name);
            repeat(out, ')', 1);
        }
        if (field->kind == FIELD_PATH) {
            repeat(out, '.', 1);
            write_string(out, field->step.member->name);
        } else if (field->kind == INDEX_PATH || field->kind == RANGE_PATH) {
            write_string(out, "[");
            slot(out, field->step.range.start, NULL);
            if (field->kind == RANGE_PATH) {
                write_string(out, "..");
                slot(out, field->step.range.end, NULL);
            }
            write_string(out, "]");
        }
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
    if (op.kind == PARAMETER_OPERAND) {
        write_string(out, op.source.parameter->name);
        return;
    }
    if (op.kind == TEXT_OPERAND) {
        show_text(out, *op.source.text);
        return;
    }
    show_literal(out, op.type, op.value);
    if (op.type.kind == FLOAT || op.type.kind == SIGNED || op.type.kind == UNSIGNED) {
        write_string(out, "_");
        write_string(out, op.type.name);
    }
}

static void show_constant(Buffer *out, const Dumped *dumped, DataSource source, size_t start,
                          Layout layout) {
    const Expr *e = source.expr;
    if (source.kind == TEXT_BYTES) {
        show_text(out, e->value.text);
        return;
    }
    write_string(out, "const ");
    if (source.kind == GLOBAL_BYTES && e->kind == GLOBAL) {
        write_string(out, e->named->function->qualified);
        return;
    }
    if (source.kind == HEAP_BYTES) {
        write_string(out, "Array<u");
        decimal(out, 8 * layout.alignment);
        write_string(out, ", ");
        decimal(out, layout.size / layout.alignment);
        write_string(out, ">");
    } else {
        write_string(out, e->kind == CLOSURE ? "()" : e->type.name);
    }
    write_string(out, " \"");
    const char *digits = "0123456789abcdef";
    const size_t bytes = layout.size;
    for (size_t j = 0; j < bytes; ++j) {
        const unsigned byte = (unsigned char)dumped->checked->constants.data[start + j];
        repeat(out, digits[byte >> 4U], 1);
        repeat(out, digits[byte & 15U], 1);
    }
    repeat(out, '"', 1);
    if (source.kind == GLOBAL_BYTES && !holds_reference(e->type)) {
        return;
    }
    const Links links = dumped->links;
    const char *before = " (";
    for (size_t j = first_link(links, start);
         j < links.count && links.items[j].offset - start < bytes; ++j) {
        const Relocation *link = &links.items[j];
        write_string(out, before);
        before = ", ";
        decimal(out, link->offset - start);
        write_string(out, ": ");
        show_constant(out, dumped, link->source, link->target - link->addend, link->layout);
        if (link->addend) {
            write_string(out, " + ");
            decimal(out, link->addend);
        }
    }
    if (*before == ',') {
        repeat(out, ')', 1);
    }
}

static void instruction(Buffer *out, const Instruction *i, const Dumped *dumped,
                        const Function *caller) {
    const Checked *checked = dumped->checked;
    if (i->kind >= COPY && i->kind <= INVOKE && i->dest != SIZE_MAX) {
        slot(out, i->dest, i->field);
        write_string(out, " = ");
    }
    switch (i->kind) {
    case LIVE:
    case DEAD:
    case DEINIT:
        write_string(out, i->kind == LIVE   ? "StorageLive("
                          : i->kind == DEAD ? "StorageDead("
                                            : "Deinit(");
        slot(out, i->dest, i->field);
        write_string(out, ")");
        break;
    case FUNCTION_REF:
    case SHADER_REF:
        write_string(out, i->kind == SHADER_REF ? "&shader " : "extern fn ");
        write_string(out, symbol_name(out->arena, i->data.function, checked));
        break;
    case COPY:
        value(out, i->args[0]);
        break;
    case ADDRESS:
        write_string(out, i->args[0].slot != SIZE_MAX && i->type.kind == MUT_REF ? "&mut " : "&");
        if (i->args[0].slot == SIZE_MAX) {
            show_constant(out, dumped,
                          (DataSource){.kind = GLOBAL_BYTES, .expr = i->data.address.of},
                          i->data.address.start, layout_of(i->args[0].type));
        } else {
            slot(out, i->args[0].slot, i->args[0].field);
        }
        break;
    case UPCAST_TYPE:
    case ERASE_TYPE: {
        const bool own = i->kind == ERASE_TYPE && i->data.erased.owned;
        if (own) {
            write_string(out, "Own(");
            slot(out, i->args[0].slot, i->args[0].field);
        } else {
            write_string(out, "Erase(");
            value(out, i->args[0]);
        }
        write_string(out, " as ");
        if (own) {
            write_string(out, i->type.name);
        } else {
            const Type to = *element_of(i->type);
            if (bound_if_any(to)) {
                write_string(out, "dyn ");
                write_string(out, bound_name(out->arena, object_bound(to)));
            } else {
                write_string(out, to.name);
            }
        }
        repeat(out, ')', 1);
        break;
    }
    case MAKE_SLICE:
        write_string(out, "Parts(");
        value(out, i->args[0]);
        write_string(out, ", ");
        value(out, i->args[1]);
        repeat(out, ')', 1);
        break;
    case TO_SLICE:
    case CAST:
    case LENGTH:
    case DISCRIMINANT:
        if (i->kind == CAST) {
            static const char *const names[] = {[CAST_SAME_BYTES] = "Cast(",
                                                [CAST_TO_POINTER] = "Pointer(",
                                                [CAST_TO_ADDRESS] = "Address(",
                                                [CAST_FROM_ADDRESS] = "FromAddress("};
            write_string(out, names[i->data.cast]);
        } else {
            write_string(out, i->kind == DISCRIMINANT ? "discriminant("
                              : i->kind == LENGTH     ? "Len("
                                                      : "Unsize(");
        }
        value(out, i->args[0]);
        repeat(out, ')', 1);
        break;
    case ASSEMBLE: {
        const Record *tuple = whole_record(i->type);
        const Variant *variant = i->data.variant;
        if ((i->type.kind == STRUCT_TYPE && !is_closure(i->type)) || variant) {
            write_string(out, i->type.name);
        }
        if (variant) {
            repeat(out, '.', 1);
            write_string(out, variant->name);
            if (!i->arg_count) {
                break;
            }
        }
        repeat(out, tuple ? '(' : '[', 1);
        for (size_t j = 0; j < i->arg_count; j++) {
            if (j) {
                write_string(out, ", ");
            }
            if (tuple) {
                write_string(out, tuple->members[first_member(i) + j].name);
                write_string(out, ": ");
            }
            value(out, i->args[j]);
        }
        repeat(out, tuple ? ')' : ']', 1);
        break;
    }
    case REPEAT_VALUE:
        write_string(out, "Repeat(");
        value(out, i->args[0]);
        write_string(out, " as ");
        write_string(out, i->type.name);
        repeat(out, ')', 1);
        break;
    case DYNAMIC_LAYOUT:
        write_string(out, i->data.measured.word == TABLE_SIZE ? "SizeOfValue(" : "AlignOfValue(");
        value(out, i->args[0]);
        repeat(out, ')', 1);
        break;
    case QUERY_LAYOUT:
        write_string(out, i->data.measured.word == TABLE_SIZE ? "SizeOf(" : "AlignOf(");
        write_string(out, i->data.measured.of->name);
        repeat(out, ')', 1);
        break;
    case OFFSET: {
        const Intrinsic op = i->data.step;
        write_string(out, op == PTR_DISTANCE ? "Distance(" : "Offset(");
        value(out, i->args[0]);
        write_string(out, op == PTR_ADD ? " + " : " - ");
        value(out, i->args[1]);
        repeat(out, ')', 1);
        break;
    }
    case CALCULATE:
        write_string(out, op_name(i->data.op));
        write_string(out, "(");
        value(out, i->args[0]);
        if (i->data.op != V_NEG && i->data.op != V_NOT) {
            write_string(out, ", ");
            value(out, i->args[1]);
        }
        write_string(out, ")");
        break;
    case INTRINSIC: {
        const Builtin op = i->data.builtin.op;
        write_string(out, builtin_name(op));
        repeat(out, '(', 1);
        value(out, i->args[0]);
        if (op == EXACT || op == WRAPPING || op == FITS) {
            write_string(out, " to ");
            write_string(out, converted_to(i).name);
        } else if (method_arity(op)) {
            write_string(out, ", ");
            value(out, i->args[1]);
            if (method_arity(op) == 2) {
                write_string(out, ", ");
                value(out, i->args[2]);
            }
        }
        repeat(out, ')', 1);
        break;
    }
    case INVOKE: {
        const bool direct = i->data.call.kind == CALL_DIRECT;
        const bool table = call_by_table(i) && (!caller->generics.count || caller->origin);
        const bool waits = i->data.call.callee->waits && (table || direct);
        write_string(out, waits ? "await " : "call ");
        if (!direct) {
            if (table) {
                write_string(out, "slot ");
                decimal(out, i->data.call.method_slot - first_method(checked));
                write_string(out, " of ");
            }
            value(out, i->args[0]);
        } else {
            write_string(out, symbol_name(out->arena, i->data.call.callee, checked));
        }
        write_string(out, "(");
        const size_t first = direct ? 0 : 1;
        for (size_t a = first; a < i->arg_count; a++) {
            if (a != first) {
                write_string(out, ", ");
            }
            value(out, i->args[a]);
        }
        write_string(out, ") -> ");
        label(out, i->target);
        break;
    }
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
    case ASSERT_VALUE:
        write_string(out, "assert(");
        value(out, i->args[0]);
        write_string(out, ", \"");
        write_string(out, trap_message(i->data.trap));
        write_string(out, "\") -> ");
        label(out, i->target);
        break;
    case SWITCH: {
        write_string(out, "switch ");
        value(out, i->args[0]);
        write_string(out, " [");
        const Switch *branch = &i->data.branch;
        for (const SwitchCase *arm = branch->cases; arm < branch->cases + branch->count; ++arm) {
            if (i->args[0].type.kind == SIGNED) {
                show_literal(out, i->args[0].type, arm->value);
            } else {
                decimal(out, arm->value);
            }
            write_string(out, ": ");
            label(out, arm->target);
            write_string(out, ", ");
        }
        write_string(out, "else: ");
        label(out, branch->other);
        write_string(out, "]");
        break;
    }
    case RET:
        write_string(out, "return");
        break;
    }
    write_string(out, "\n");
}

static void dump_mir_body(const Dumped *dumped, Buffer *out, const Function *f) {
    if (!f->mir) {
        return;
    }
    write_string(out, f->origin ? symbol_name(out->arena, f, dumped->checked) : f->qualified);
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
            instruction(out, i, dumped, f);
        }
    }
}

// Appends the bodies of a program, but for those of a `core` that is brought, in the order of their
// texts: a function before the closures in it, and the same whatever the order they were checked
// in.
static void dump_bodies(const Dumped *dumped, Buffer *out, DumpBody *dump) {
    const Checked *checked = dumped->checked;
    size_t count = 0;
    for (const Function *f = checked->bodies; f; f = f->next_body) {
        ++count;
    }
    Buffer *bodies = NEW(out->arena, Buffer, count);
    count = 0;
    for (const Function *f = checked->bodies; f; f = f->next_body) {
        if (!is_brought(f->package)) {
            bodies[count] = (Buffer){.arena = out->arena};
            dump(dumped, &bodies[count++], f);
        }
    }
    append_sorted(out, bodies, count);
}

void dump_mir(const Checked *checked, Buffer *out) {
    const Dumped dumped = {.checked = checked, .links = sort_links(checked)};
    dump_bodies(&dumped, out, dump_mir_body);
}

static void dump_hir_body(const Dumped *dumped, Buffer *out, const Function *f) {
    (void)dumped;
    if (f->enclosing) {
        return;
    }
    show_body(out, f);
    for (const Function *inner = f->first_closure; inner; inner = inner->next_closure) {
        show_body(out, inner);
    }
}

void dump_hir(const Checked *checked, Buffer *out) {
    const Dumped dumped = {.checked = checked};
    dump_bodies(&dumped, out, dump_hir_body);
}
