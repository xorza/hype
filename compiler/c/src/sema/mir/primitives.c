#include "lower.h"
#include "sema/drive/check.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/traits.h"
#include "sema/types/instance.h"
#include <assert.h>
#include <string.h>

static Operand literal_text(Builder *b, const Expr *call, Type type, Text text) {
    Expr *e = new_expr(b->arena, call->node, LITERAL, type, NULL);
    e->value.text = text;
    return operand(b, e);
}
static Operand panic_place(Builder *b, const Expr *call, Type type) {
    Buffer text = {.arena = b->arena};
    write_location(&text, b->function, call);
    write_string(&text, ": panic: ");
    return literal_text(b, call, type, (Text){.data = text.data, .length = text.length});
}
static Operand lent_copy(Builder *b, const Expr *call, Expr *source, Operand side) {
    const size_t copy = local(b, side.type, NULL);
    emit(b, (Instruction){.kind = COPY, .args = (Operand[1]){side}, .dest = copy, .at = call});
    const Type ref = reference_to(b->checked->program->arena, SHARED_REF, side.type);
    const size_t slot = local(b, ref, NULL);
    const Expr *at = new_expr(b->arena, call->node, BORROW, ref, source);
    emit(b, (Instruction){.kind = ADDRESS,
                          .args = (Operand[1]){{.type = side.type, .slot = copy}},
                          .dest = slot,
                          .at = at});
    return (Operand){.type = ref, .slot = slot};
}
static Operand shown_side(Builder *b, const Expr *call, Expr *source, Operand side, Type target) {
    const bool lent = call->first->kind == CALL;
    const Type compared = lent ? *element_of(side.type) : side.type;
    const bool need_ref = !lent || unsized(compared);
    const Type shown = need_ref ? side.type : compared;
    if (need_ref) {
        side = lent_copy(b, call, source, side);
    }
    Trait *show = object_bound(*element_of(target))->trait;
    Bound goal = {.trait = show, .args = fresh_arguments(b->arena, show->generics)};
    goal.args.args[0].type = shown;
    if (select_impl(b->checked->program->arena, &goal).kind == MISSING) {
        const char *name = combine(b->arena, "`", compared.name, "`, which has no `Show`");
        const Type str = reference_to(b->checked->program->arena, SHARED_REF, primitive("Str"));
        side = lent_copy(b, call, source,
                         literal_text(b, call, str, (Text){.data = name, .length = strlen(name)}));
    }
    const size_t slot = local(b, target, NULL);
    const Expr *at = new_expr(b->arena, call->node, ERASE, target, source);
    emit(b, (Instruction){.kind = ERASE_TYPE, .args = (Operand[1]){side}, .dest = slot, .at = at});
    return (Operand){.type = target, .slot = slot};
}
bool lower_comparison_assertion(Builder *b, const Expr *call) {
    const Expr *cond = call->first;
    if ((cond->kind != BINARY && cond->kind != CALL) || cond->node->kind != N_BINARY) {
        return false;
    }
    const Tag op = tag_of(cond->node, R_OP);
    Function *fail = lang_function(b->checked, LI_ASSERT_FAILED_AT);
    if (!fail || op < V_EQ || op > V_GE) {
        return false;
    }
    if (fail->invalid || fail->arity != 4 || !reference(fail->params[2].type) ||
        element_of(fail->params[2].type)->kind != DYN_TYPE) {
        return false;
    }
    Expr *left = cond->first, *right = left->next;
    const size_t holds = local(b, cond->type, NULL);
    Operand *sides = NULL;
    if (left->kind == TAKE || right->kind == TAKE) {
        sides = NEW(b->arena, Operand, 2);
        sides[0] = in_temp(b, left);
        sides[1] = in_temp(b, right);
    } else {
        sides = call_arguments(b, left, 2, NO_INTRINSIC);
    }
    if (cond->kind == BINARY) {
        emit(b, (Instruction){.kind = CALCULATE,
                              .data.op = op,
                              .at = cond,
                              .dest = holds,
                              .args = (Operand[2]){sides[0], sides[1]}});
    } else {
        BasicBlock *next = fresh(b);
        emit(b,
             (Instruction){.kind = INVOKE,
                           .at = cond,
                           .dest = holds,
                           .args = sides,
                           .target = next,
                           .data.call = &(Invocation){.arity = 2, .callee = cond->value.callee}});
        place(b, next);
    }
    BasicBlock *failure = fresh(b), *next = fresh(b);
    emit(b, (Instruction){.kind = SWITCH,
                          .at = call,
                          .args = (Operand[1]){{.slot = holds, .type = cond->type}},
                          .target = failure,
                          .data.branch = &(Branch){.other = next}});
    place(b, failure);
    Cleanup *mark = b->cleanup;
    static const char *const operators[] = {"==", "!=", "<", "<=", ">", ">="};
    const char *name = operators[op - V_EQ];
    Operand *args = NEW(b->arena, Operand, 4);
    args[0] = panic_place(b, call, fail->params[0].type);
    args[1] =
        literal_text(b, call, fail->params[1].type, (Text){.data = name, .length = strlen(name)});
    args[2] = shown_side(b, call, left, sides[0], fail->params[2].type);
    args[3] = shown_side(b, call, right, sides[1], fail->params[3].type);
    const size_t result = local(b, fail->result, NULL);
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){.kind = INVOKE,
                          .at = call,
                          .dest = result,
                          .args = args,
                          .target = after,
                          .data.call = &(Invocation){.callee = fail, .arity = 4}});
    place(b, after);
    unwind(b, mark, call);
    jump(b, next);
    place(b, next);
    return true;
}
static void assert_true(Builder *b, const Expr *at, Operand value, Trap trap) {
    BasicBlock *after = fresh(b);
    emit(b, (Instruction){.kind = ASSERT_VALUE,
                          .at = at,
                          .args = (Operand[1]){value},
                          .target = after,
                          .data.trap = trap});
    place(b, after);
    if (at->type.kind == NEVER) {
        stop_after_never(b);
    }
}
typedef struct {
    const Expr *call;
    Type text;
    Expr **tail;
    size_t count;
} FileTexts;
static void add_file(Builder *b, FileTexts *to, const char *path, Text source) {
    const Text parts[2] = {{.data = path, .length = strlen(path)}, source};
    for (size_t i = 0; i < 2; i++) {
        Expr *part = new_expr(b->arena, to->call->node, LITERAL, to->text, NULL);
        part->value.text = parts[i];
        *to->tail = part;
        to->tail = &part->next;
        ++to->count;
    }
}
// The files of the library, the path of each, from the library's folder, before its text.
static Operand library_files(Builder *b, const Expr *call) {
    Expr *files = NULL;
    FileTexts texts = {.call = call, .text = *element_of(*element_of(call->type)), .tail = &files};
    for (Library which = LIBRARY_CORE; which < LIBRARY_COUNT; ++which) {
        const Package *p = b->checked->program->library[which];
        if (!p) {
            continue;
        }
        const char *folder = combine(b->arena, library_label(which), "/", "");
        add_file(b, &texts, combine(b->arena, folder, "package.hon", ""),
                 p->manifest.syntax.file.text);
        const char *source = combine(b->arena, folder, "src/", "");
        for (const Module *m = p->modules; m; m = m->next) {
            // The options have the file of the manifest.
            if (m->syntax == &p->manifest.syntax) {
                continue;
            }
            add_file(b, &texts, combine(b->arena, source, m->name, ".hype"), m->syntax->file.text);
        }
    }
    const Argument length = {.type = primitive("usize"), .bits = texts.count};
    Expr *array =
        new_expr(b->arena, call->node, ARRAY, array_of(b->arena, texts.text, length), files);
    Expr *lent = new_expr(b->arena, call->node, BORROW,
                          reference_to(b->checked->program->arena, SHARED_REF, array->type), array);
    Expr *slice = new_expr(b->arena, call->node, UNSIZE, call->type, lent);
    const Type ref = reference_to(b->checked->program->arena, SHARED_REF, call->type);
    const size_t slot = local(b, ref, NULL);
    emit(b, (Instruction){.kind = ADDRESS,
                          .at = new_expr(b->arena, call->node, BORROW, ref, slice),
                          .dest = slot,
                          .args = (Operand[1]){{.type = call->type, .slot = SIZE_MAX}},
                          .data.constant = promote(b->checked, slice)});
    return pointed_to(b->arena, (Operand){.type = ref, .slot = slot});
}
bool lower_primitive(Builder *b, const Expr *expr, size_t dest, Operand *args) {
    const Function *f = expr->value.callee;
    const Intrinsic op = f->intrinsic;
    Operand computed_value = {.slot = SIZE_MAX};
    Instruction i = {.at = expr, .dest = dest, .args = args};
    switch (op) {
    case LIBRARY_FILES:
        i.kind = COPY;
        computed_value = library_files(b, expr);
        i.args = &computed_value;
        break;
    case TARGET_OS:
    case TARGET_ARCH: {
        const Target target = b->checked->program->target;
        const char *name = op == TARGET_OS ? os_variant(target.os) : arch_variant(target.arch);
        const Variant *variant = variant_named(record_if_any(expr->type), name);
        assert(variant && !variant->count);
        Expr *value = new_expr(b->arena, expr->node, VARIANT, expr->type, NULL);
        value->value.variant = variant;
        into(b, value, dest);
        return true;
    }
    case ARRAY_FILLED:
        i.kind = REPEAT_VALUE;
        break;
    case SIZE_OF:
    case ALIGN_OF:
        i.kind = QUERY_LAYOUT;
        i.data.constant = op == SIZE_OF ? TABLE_SIZE : TABLE_ALIGNMENT;
        computed_value = (Operand){.type = f->generics.args[0].type, .slot = SIZE_MAX};
        i.args = &computed_value;
        break;
    case PTR_ADD:
    case PTR_SUB:
    case PTR_DISTANCE:
        i.kind = OFFSET;
        break;
    case FROM_PARTS:
    case FROM_PARTS_MUT:
        i.kind = MAKE_SLICE;
        break;
    case PTR_CAST:
    case PTR_CAST_MUT:
    case PTR_ADDRESS:
    case FROM_ADDRESS:
        i.kind = CAST;
        if (layout_of(expr->type).size < layout_of(args[0].type).size) {
            args[0].type = primitive("usize");
        }
        break;
    case SLICE_PTR:
    case SLICE_MUT_PTR:
    case STR_BYTES:
    case STR_FROM_BYTES:
        i.kind = CAST;
        args[0].moving = false;
        if (layout_of(expr->type).size < layout_of(args[0].type).size) {
            args[0].type = primitive("usize");
        }
        break;
    case VALUE_SIZE:
    case VALUE_ALIGN:
        i.data.constant = op == VALUE_SIZE ? TABLE_SIZE : TABLE_ALIGNMENT;
        measure_pointee(&i);
        break;
    case SEQ_LEN:
        i.kind = LENGTH;
        args[0] = pointed_to(b->arena, args[0]);
        break;
    case PTR_READ:
        i.kind = COPY;
        args[0] = pointed_to(b->arena, args[0]);
        break;
    case PTR_DROP:
        destroy(b, pointed_to(b->arena, args[0]), expr);
        return true;
    case PTR_WRITE: {
        const Operand target = pointed_to(b->arena, args[0]);
        args[0] = args[1];
        i.kind = COPY;
        i.dest = target.slot;
        i.field = target.field;
        break;
    }
    case PANIC_END:
    case OUT_OF_MEMORY:
    case UNREACHABLE_CODE:
    case NOT_IMPLEMENTED: {
        const Trap trap = op == PANIC_END          ? FINISH_PANIC
                          : op == OUT_OF_MEMORY    ? ALLOC_FAILED
                          : op == UNREACHABLE_CODE ? REACHED_UNREACHABLE
                                                   : UNIMPLEMENTED;
        assert_true(b, expr, (Operand){.type = primitive("bool"), .slot = SIZE_MAX}, trap);
        return true;
    }
    case FORGET: {
        const size_t slot = add_local(b->arena, b->mir, args[0].type, NULL);
        emit(b, (Instruction){.kind = LIVE, .dest = slot});
        emit(b,
             (Instruction){.kind = COPY, .args = (Operand[1]){args[0]}, .dest = slot, .at = expr});
        emit(b, (Instruction){.kind = DEAD, .dest = slot, .at = expr});
        return true;
    }
    case PANIC: {
        Function *panic = lang_function(b->checked, LI_PANIC_AT);
        if (!panic || panic->invalid || panic->arity != 2) {
            return false;
        }
        Operand *params = NEW(b->arena, Operand, 2);
        params[0] = panic_place(b, expr, panic->params[0].type);
        params[1] = args[0];
        BasicBlock *next = fresh(b);
        emit(b, (Instruction){.kind = INVOKE,
                              .dest = dest,
                              .at = expr,
                              .args = params,
                              .target = next,
                              .data.call = &(Invocation){.arity = 2, .callee = panic}});
        place(b, next);
        stop_after_never(b);
        return true;
    }
    case ASSERT_TRUE:
        assert_true(b, expr, args[0], ASSERT_FAILED);
        return true;
    default:
        return false;
    }
    emit(b, i);
    return true;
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
