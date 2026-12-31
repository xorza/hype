#include "encoding.h"
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "units.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void show(const char *title, Text code) {
    (void)fprintf(stderr, "%s", title);
    for (size_t i = 0; i < code.length; i++) {
        (void)fprintf(stderr, " %02x", (unsigned)(unsigned char)code.data[i]);
    }
    (void)fprintf(stderr, "\n");
}
void is(Buffer *out, const char *file, int line, Text expected) {
    const Text got = {.data = out->data, .length = out->length};
    out->length = 0;
    if (got.length == expected.length &&
        (!got.length || !memcmp(got.data, expected.data, got.length))) {
        return;
    }
    (void)fprintf(stderr, "%s:%d: an instruction differs\n", file, line);
    show("expected", expected);
    show("encoded ", got);
    abort();
}

Operand constant(const char *type, uint64_t value) {
    return (Operand){.type = primitive(type), .slot = SIZE_MAX, .value = value};
}
Type tested_numbers(Arena *arena) {
    const Type element = array_of(arena, primitive("i32"), (Argument){.bits = 256});
    return array_of(arena, element, (Argument){.bits = 3});
}

// Where a panic says it is.
static const Token first = {.span = {.start = 0, .end = 0}};
static const Node place = {.first = &first};
static void with_constants(Tested *t, const char *type) {
    for (size_t i = 0; i < sizeof t->args / sizeof *t->args; i++) {
        t->args[i] = constant(type, 0);
    }
    t->expr.node = &place;
    t->instruction.args = t->args;
    t->instruction.at = &t->expr;
    t->instruction.dest = SIZE_MAX;
}
void tested_operator(Tested *t, InstructionKind kind, Tag op, const char *type) {
    const size_t count = op == V_NEG || op == V_NOT ? 1 : 2;
    *t = (Tested){.instruction = {.kind = kind, .arg_count = count, .data.op = op},
                  .expr = {.value.operation.op = FITS}};
    with_constants(t, type);
}
void tested_builtin(Tested *t, Builtin op, const char *from, const char *to) {
    *t = (Tested){.instruction = {.kind = INTRINSIC, .arg_count = 1 + method_arity(op)},
                  .to = primitive(to)};
    t->expr = (Expr){.type = t->to, .value.operation = {.op = op, .target = &t->to}};
    with_constants(t, from);
}

static Instruction sample(Arena *arena, InstructionKind kind, size_t count, Type type) {
    Operand *args = NEW(arena, Operand, count);
    for (size_t i = 0; i < count; i++) {
        args[i] = (Operand){.type = type, .slot = i ? FAR : NEAR};
    }
    return (Instruction){.kind = kind, .args = args, .arg_count = count, .dest = SIZE_MAX};
}
static Instruction moved(Arena *arena, Intrinsic op) {
    const Type element = *element_of(tested_numbers(arena));
    Instruction i = sample(arena, OFFSET, 2, reference_to(arena, RAW_PTR, element));
    Function *callee = NEW(arena, Function, 1);
    *callee = (Function){.intrinsic = op};
    Expr *at = NEW(arena, Expr, 1);
    *at = (Expr){.value.callee = callee};
    i.at = at;
    i.args[0].slot = i.args[1].slot = SIZE_MAX;
    return i;
}
static Instruction told(Arena *arena, size_t variants, size_t holder) {
    Record *record = NEW(arena, Record, 1);
    *record = (Record){.layout = laid_out(1, 1),
                       .variant_count = variants,
                       .tag = {.width = 1, .holder = holder, .first = 2}};
    return sample(arena, DISCRIMINANT, 1, (Type){.kind = ENUM_TYPE, .data.record = record});
}
static Instruction called(Arena *arena, size_t arity, size_t slot, Type result) {
    Instruction i = sample(arena, INVOKE, 2, primitive("usize"));
    Function *callee = NEW(arena, Function, 1);
    *callee = (Function){.arity = 1, .result = result};
    i.arg_count = arity;
    i.data.call = (Invocation){
        .kind = slot ? CALL_METHOD : CALL_DIRECT, .callee = callee, .method_slot = slot};
    return i;
}
static Samples samples_for(Arena *arena, BasicBlock *target) {
    const Type element = *element_of(tested_numbers(arena));
    Samples s = {
        .add = moved(arena, PTR_ADD),
        .subtract = moved(arena, PTR_SUB),
        .distance = moved(arena, PTR_DISTANCE),
        .first_of_two = told(arena, 2, 0),
        .last_of_two = told(arena, 2, 1),
        .first_of_many = told(arena, 66, 0),
        .upcast = sample(arena, UPCAST_TYPE, 1, primitive("usize")),
        .address = sample(arena, ADDRESS, 1, element),
        .copy = sample(arena, COPY, 1, element),
        .same_text = sample(arena, CALCULATE, 2, reference_to(arena, SHARED_REF, primitive("Str"))),
        .select = sample(arena, SWITCH, 1, primitive("u64")),
        .external = called(arena, 2, 0, primitive("f64")),
        .method = called(arena, 1, 5, (Type){.kind = UNIT}),
    };
    s.upcast.data.constant = 40;
    s.copy.dest = FAR;
    s.same_text.data.op = V_EQ;
    SwitchCase *cases = NEW(arena, SwitchCase, 2);
    cases[0] = (SwitchCase){.value = 0, .target = target};
    cases[1] = (SwitchCase){.value = 5, .target = target};
    s.select.data.branch = (Switch){.cases = cases, .count = 2, .other = target};
    s.external.args[0] = constant("f64", 0);
    s.external.args[1] = constant("u32", 7);
    s.external.target = s.method.target = target;
    return s;
}

const Checked *checked_with(Arena *arena, Function *runtime) {
    Program *program = NEW(arena, Program, 1);
    *program = (Program){.arena = arena};
    Item *item = NEW(arena, Item, 1);
    *item = (Item){.value.function = runtime};
    Checked *checked = NEW(arena, Checked, 1);
    *checked = (Checked){.program = program, .entry = runtime};
    checked->lang.items[LI_RUNTIME_FAULT] = item;
    checked->lang.items[LI_RUNTIME_THREAD] = checked->lang.items[LI_RUNTIME_FREE] = item;
    return checked;
}

void hold_encodings(Arena *arena) {
    size_t offsets[] = {[NEAR] = FRAME_SIZE - 4095, [FAR] = FRAME_SIZE - 4096};
    Mir mir = {.offsets = offsets, .frame_size = FRAME_SIZE};
    Syntax syntax = {.arena = arena,
                     .file = source_make(arena, "main.hype", (Text){.data = "", .length = 0})};
    Module module = {.syntax = &syntax, .name = "main"};
    Package package = {.manifest.name = "encoding"};
    const Function function = {.package = &package,
                               .module = &module,
                               .name = "tested",
                               .result = {.kind = UNIT},
                               .mir = &mir};
    Buffer code = {.arena = arena};
    BasicBlock target = {.id = 0};
    const Samples samples = samples_for(arena, &target);
    hold_arm(&code, &function, &samples);
    hold_x86(&code, &function, &samples);
}
