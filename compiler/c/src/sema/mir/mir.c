#include "mir.h"
#include "base/arena.h"
#include "constants.h"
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
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <string.h>

SwitchCase first_case(const Instruction *i) {
    assert(i->kind == SWITCH);
    return (SwitchCase){
        .value = i->data.branch->value, .target = i->target, .next = i->data.branch->more};
}
Operand pointed_to(Arena *arena, Operand base) {
    assert(element_if_any(base.type));
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){.kind = DEREF_PATH, .parent = base.field, .container = base.type};
    base.type = *element_of(base.type);
    base.field = path;
    base.moving = false;
    return base;
}

Operand project(Arena *arena, Operand base, const Member *field) {
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){
        .kind = FIELD_PATH, .member = field, .container = base.type, .parent = base.field};
    base.type = field->type;
    base.field = path;
    base.moving = !copyable(field->type);
    return base;
}
size_t add_local(Arena *arena, Mir *m, Type type, const char *name) {
    Local *l = NEW(arena, Local, 1);
    *l = (Local){.type = type, .name = name, .slot = m->count++, .next = NULL};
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
// Whether a write to the place reads what a local holds: a part of the local itself is written with
// nothing of it read.
bool through_reference(const Projection *field) {
    for (; field; field = field->parent) {
        if (field->kind == DEREF_PATH) {
            return true;
        }
    }
    return false;
}
size_t stride_of(const Projection *field) {
    const Type sequence = field->container;
    return sequence.kind == STR_TYPE ? 1 : layout_of(*element_of(sequence)).size;
}
size_t field_start(const Expr *e) {
    return e->kind == VARIANT ? e->value.variant->start : 0;
}
size_t field_count(const Expr *e) {
    if (e->kind == VARIANT) {
        return e->value.variant->count;
    }
    const Type type = e->type;
    if (type.kind == UNIT) {
        return 0;
    }
    if (type.kind == ARRAY_TYPE) {
        return array_length(type);
    }
    if (type.kind == NEVER) {
        size_t count = 0;
        for (const Expr *field = e->first; field; field = field->next) {
            ++count;
        }
        return count;
    }
    assert(record_if_any(type));
    return record_of(type)->count;
}
size_t field_offset(Type type, size_t index) {
    return type.kind == ARRAY_TYPE ? index * layout_of(*element_of(type)).size
                                   : record_of(type)->members[index].offset;
}
size_t input_count(const Instruction *i) {
    switch (i->kind) {
    case ASSEMBLE:
        return field_count(i->at);
    case INVOKE:
        return i->data.call->arity;
    case INTRINSIC:
        return 1 + method_arity(i->at->value.operation.op);
    case OFFSET:
    case MAKE_SLICE:
        return 2;
    case FUNCTION_REF:
    case QUERY_LAYOUT:
        return 0;
    case CALCULATE:
        return i->data.op == V_NEG || i->data.op == V_NOT ? 1 : 2;
    case COPY:
    case REPEAT_VALUE:
    case DISCRIMINANT:
    case DYNAMIC_LAYOUT:
    case ADDRESS:
    case CAST:
    case LENGTH:
    case TO_SLICE:
    case UPCAST_TYPE:
    case ERASE_TYPE:
    case ASSERT_VALUE:
    case SWITCH:
        return 1;
    case LIVE:
    case DEAD:
    case DEINIT:
    case DESTROY:
    case GOTO:
    case RET:
        return 0;
    }
    return 0;
}
size_t operand_count(const Instruction *i) {
    // The drop and layout queries carry a type without reading a value.
    return i->kind == DESTROY || i->kind == QUERY_LAYOUT ? 1 : input_count(i);
}
Instruction *copy_instruction(Arena *arena, const Instruction *source) {
    Instruction *i = NEW(arena, Instruction, 1);
    *i = *source;
    if (i->kind == INVOKE) {
        i->data.call = NEW(arena, Invocation, 1);
        *i->data.call = *source->data.call;
    } else if (i->kind == SWITCH) {
        i->data.branch = NEW(arena, Branch, 1);
        *i->data.branch = *source->data.branch;
    }
    return i;
}
Instruction *make_instruction(Arena *arena, BasicBlock *block, Instruction value) {
    Instruction *i = copy_instruction(arena, &value);
    // Constructors and calls assemble their variable-length argument lists in the arena.
    if (value.args && value.kind != ASSEMBLE && value.kind != INVOKE) {
        const size_t count = operand_count(i);
        i->args = NEW(arena, Operand, count);
        memcpy(i->args, value.args, count * sizeof(Operand));
    }
    append_instruction(block, i);
    return i;
}

Type written_type(const Instruction *i) {
    if (i->kind == INVOKE) {
        return i->data.call->callee->result;
    }
    if (i->kind == DISCRIMINANT) {
        return tag_type(record_if_any(i->args[0].type));
    }
    if (i->kind == LENGTH || i->kind == DYNAMIC_LAYOUT) {
        return primitive("usize");
    }
    if (i->kind == COPY) {
        return i->args[0].type;
    }
    if (i->kind == CALCULATE) {
        if (i->data.op >= V_EQ && i->data.op <= V_GE) {
            return primitive("bool");
        }
        return i->args[0].type;
    }
    return i->at->type;
}
static void slot(Buffer *out, size_t index, const Projection *field) {
    if (field) {
        const bool parens = field->parent && field->parent->kind == DEREF_PATH;
        const Variant *variant = field->kind == FIELD_PATH ? field->member->variant : NULL;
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
            write_string(out, field->member->name);
        } else if (field->kind == INDEX_PATH || field->kind == RANGE_PATH) {
            write_string(out, "[");
            slot(out, field->start, NULL);
            if (field->kind == RANGE_PATH) {
                write_string(out, "..");
                slot(out, field->end, NULL);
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
        show_text(out, op.source.literal->value.text);
        return;
    }
    show_literal(out, op.type, op.value);
    if (op.type.kind == FLOAT || op.type.kind == SIGNED || op.type.kind == UNSIGNED) {
        write_string(out, "_");
        write_string(out, op.type.name);
    }
}
const char *trap_message(Trap trap) {
    static const char *const messages[] = {[INDEX_BOUNDS] = "index out of bounds",
                                           [ALLOC_FAILED] = "memory allocation failed",
                                           [UNIMPLEMENTED] = "not implemented",
                                           [REACHED_UNREACHABLE] = "reached unreachable code",
                                           [ASSERT_FAILED] = "assertion failed",
                                           [FINISH_PANIC] = "",
                                           [SLICE_BOUNDS] = "slice bounds out of range",
                                           [CHAR_EDGE] = "not at a character's edge",
                                           [OVERFLOW] = "integer overflow",
                                           [ZERO_DIVISION] = "division by zero",
                                           [NOT_CHAR] = "number is not a character",
                                           [STACK_FULL] = "the interpreter's stack is full: 8 MiB"};
    return messages[trap];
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
        write_string(out, "extern fn ");
        write_string(out, symbol_name(out->arena, i->at->value.callee, checked));
        break;
    case COPY:
        value(out, i->args[0]);
        break;
    case ADDRESS:
        write_string(out,
                     i->args[0].slot != SIZE_MAX && i->at->type.kind == MUT_REF ? "&mut " : "&");
        if (i->args[0].slot == SIZE_MAX) {
            const Expr *value = i->at->kind == GLOBAL ? i->at : i->at->first;
            show_constant(out, dumped, (DataSource){.kind = GLOBAL_BYTES, .expr = value},
                          i->data.constant, layout_of(i->args[0].type));
        } else {
            slot(out, i->args[0].slot, i->args[0].field);
        }
        break;
    case UPCAST_TYPE:
    case ERASE_TYPE:
        if (i->at->kind == OWN) {
            write_string(out, "Own(");
            slot(out, i->args[0].slot, i->args[0].field);
        } else {
            write_string(out, "Erase(");
            value(out, i->args[0]);
        }
        write_string(out, " as ");
        if (i->at->kind == OWN) {
            write_string(out, i->at->type.name);
        } else {
            const Type to = *element_of(i->at->type);
            if (bound_if_any(to)) {
                write_string(out, "dyn ");
                write_string(out, bound_name(out->arena, object_bound(to)));
            } else {
                write_string(out, to.name);
            }
        }
        repeat(out, ')', 1);
        break;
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
            const Intrinsic op =
                i->at->kind == CALL ? i->at->value.callee->intrinsic : NO_INTRINSIC;
            write_string(out, i->at->kind == TO_POINTER ? "Pointer("
                              : op == FROM_ADDRESS      ? "FromAddress("
                              : op == PTR_ADDRESS       ? "Address("
                                                        : "Cast(");
        } else {
            write_string(out, i->kind == DISCRIMINANT ? "discriminant("
                              : i->kind == LENGTH     ? "Len("
                                                      : "Unsize(");
        }
        value(out, i->args[0]);
        repeat(out, ')', 1);
        break;
    case ASSEMBLE: {
        const Record *tuple = whole_record(i->at->type);
        if ((i->at->type.kind == STRUCT_TYPE && i->at->kind != CLOSURE) || i->at->kind == VARIANT) {
            write_string(out, i->at->type.name);
        }
        if (i->at->kind == VARIANT) {
            repeat(out, '.', 1);
            write_string(out, i->at->value.variant->name);
            if (!input_count(i)) {
                break;
            }
        }
        repeat(out, tuple ? '(' : '[', 1);
        for (size_t j = 0; j < input_count(i); j++) {
            if (j) {
                write_string(out, ", ");
            }
            if (tuple) {
                write_string(out, tuple->members[field_start(i->at) + j].name);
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
        write_string(out, i->at->type.name);
        repeat(out, ')', 1);
        break;
    case DYNAMIC_LAYOUT:
        write_string(out, i->data.constant == TABLE_SIZE ? "SizeOfValue(" : "AlignOfValue(");
        value(out, i->args[0]);
        repeat(out, ')', 1);
        break;
    case QUERY_LAYOUT:
        write_string(out, i->data.constant == TABLE_SIZE ? "SizeOf(" : "AlignOf(");
        write_string(out, i->args[0].type.name);
        repeat(out, ')', 1);
        break;
    case OFFSET: {
        const Intrinsic op = i->at->value.callee->intrinsic;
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
        const Builtin op = i->at->value.operation.op;
        write_string(out, builtin_name(op));
        repeat(out, '(', 1);
        value(out, i->args[0]);
        if (op == EXACT || op == WRAPPING || op == FITS) {
            write_string(out, " to ");
            write_string(out, converted_type(i->at).name);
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
        const bool table = i->data.call->method_slot && (!caller->generics.count || caller->origin);
        const bool waits = i->data.call->callee->waits && (table || !indirect_call(i));
        write_string(out, waits ? "await " : "call ");
        if (indirect_call(i)) {
            if (table) {
                write_string(out, "slot ");
                decimal(out, i->data.call->method_slot - first_method(checked));
                write_string(out, " of ");
            }
            value(out, i->args[0]);
        } else {
            write_string(out, symbol_name(out->arena, i->data.call->callee, checked));
        }
        write_string(out, "(");
        const size_t first = indirect_call(i) ? 1 : 0;
        for (size_t a = first; a < i->data.call->arity; a++) {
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
        const SwitchCase first_arm = first_case(i);
        for (const SwitchCase *arm = &first_arm; arm; arm = arm->next) {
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
        label(out, i->data.branch->other);
        write_string(out, "]");
        break;
    }
    case RET:
        write_string(out, "return");
        break;
    }
    write_string(out, "\n");
}
static void dump_body(const Dumped *dumped, Buffer *out, const Function *f) {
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
void dump_bodies(const Dumped *dumped, Buffer *out, DumpBody *dump) {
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
    dump_bodies(&dumped, out, dump_body);
}

void write_location(Buffer *out, const Function *f, const Expr *at) {
    const Source *file = &f->module->syntax->file;
    const size_t offset = at->node->first->span.start;
    size_t line = 0;
    while (line + 1 < file->count && file->lines[line + 1] <= offset) {
        line++;
    }
    size_t col = 1;
    for (size_t i = file->lines[line]; i < offset; col++) {
        (void)scalar(file->text.data, &i);
    }
    if (f->package->role != ROLE_BUILT || f->module->scope->checked->built != 1) {
        write_string(out, f->package->manifest.name);
        write_string(out, "/");
    }
    write_string(out, "src/");
    write_string(out, f->module->name);
    write_string(out, ".hype:");
    decimal(out, line + 1);
    write_string(out, ":");
    decimal(out, col);
}
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap) {
    if (trap == FINISH_PANIC) {
        write_string(out, "\n");
        return;
    }
    write_location(out, f, at);
    write_string(out, trap == STACK_FULL ? ": error: " : ": panic: ");
    write_string(out, trap_message(trap));
    write_string(out, "\n");
}

void measure_pointee(Instruction *i) {
    assert(element_if_any(i->args[0].type));
    const Type pointee = *element_of(i->args[0].type);
    if (unsized(pointee)) {
        i->kind = DYNAMIC_LAYOUT;
    } else {
        i->kind = QUERY_LAYOUT;
        i->args[0] = (Operand){.type = pointee, .slot = SIZE_MAX};
    }
}

LayoutQuery value_layout(const Instruction *i) {
    const Type arg = i->args[0].type;
    const Type value = arg.kind == FUNCTION_TYPE ? arg : *element_of(arg);
    if (value.kind == DYN_TYPE || value.kind == FUNCTION_TYPE) {
        return (LayoutQuery){.kind = TABLE_LAYOUT};
    }
    const bool size = i->data.constant == TABLE_SIZE;
    const Layout layout = layout_of(value.kind == SLICE_TYPE ? *element_of(value) : value);
    if (size && (value.kind == STR_TYPE || value.kind == SLICE_TYPE)) {
        return (LayoutQuery){.kind = SLICE_SIZE, .bytes = value.kind == STR_TYPE ? 1 : layout.size};
    }
    return (LayoutQuery){.kind = FIXED_LAYOUT, .bytes = size ? layout.size : layout.alignment};
}

size_t layout_value(const Instruction *i) {
    const Layout layout = layout_of(i->args[0].type);
    return i->data.constant == TABLE_SIZE ? layout.size : layout.alignment;
}
