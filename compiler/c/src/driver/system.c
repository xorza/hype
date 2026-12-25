#include "system.h"
#include <string.h>

static uint64_t number(Storage *s, Word word) {
    if (word.address) {
        storage_error(s, POINTER_AS_NUMBER);
    }
    return word.bits;
}
static uint64_t stream_write(System *io, const Word *args) {
    Storage *s = io->storage;
    const uint64_t file = number(s, args[0]);
    const size_t length = (size_t)number(s, args[2]);
    if (file != 1 && file != 2) {
        return 0 - UINT64_C(9);
    }
    const Cells text = access_memory(s, args[1], (Layout){length, 1}, OBSERVE);
    if (!check_bytes(s, text, length)) {
        return 0;
    }
    append(file == 1 ? io->output : &io->program->diagnostics,
           (Text){(const char *)text.bytes, length});
    return length;
}
static uint64_t stream_read(System *io, const Word *args) {
    return number(io->storage, args[0]) == 0 ? 0 : 0 - UINT64_C(9);
}
static bool linux_call(System *io, const Word *args, Word *result) {
    const bool arm = io->program->target.arch == ARCH_AARCH64;
    const uint64_t call = number(io->storage, args[0]);
    if (call == (arm ? 64U : 1U)) {
        result->bits = stream_write(io, args + 1);
    } else if (call == (arm ? 63U : 0U)) {
        result->bits = stream_read(io, args + 1);
    } else {
        return false;
    }
    return true;
}
static bool mac_call(System *io, const Function *f, const Word *args, Word *result) {
    if (f->arity == 3 && !strcmp(f->result.name, "isize")) {
        if (!strcmp(f->name, "write")) {
            result->bits = stream_write(io, args);
            return true;
        }
        if (!strcmp(f->name, "read")) {
            result->bits = stream_read(io, args);
            return true;
        }
    }
    return false;
}
static uint64_t unit_at(Storage *s, Cells text, size_t index, uint64_t ignore_case) {
    const uint64_t unit = get_number(s, cells_at(text, index * 2), 2);
    return ignore_case && unit >= 'a' && unit <= 'z' ? unit - ('a' - 'A') : unit;
}
static uint64_t compare_units(Storage *s, const Word *args) {
    const size_t left = (size_t)number(s, args[1]);
    const size_t right = (size_t)number(s, args[3]);
    const uint64_t ignore_case = number(s, args[4]);
    if (left > SIZE_MAX / 2 || right > SIZE_MAX / 2) {
        storage_error(s, PAST_END);
        return 0;
    }
    const Cells a = access_memory(s, args[0], (Layout){left * 2, 2}, OBSERVE);
    const Cells b = access_memory(s, args[2], (Layout){right * 2, 2}, OBSERVE);
    for (size_t i = 0; !s->fault && i < left && i < right; i++) {
        const uint64_t x = unit_at(s, a, i, ignore_case);
        const uint64_t y = unit_at(s, b, i, ignore_case);
        if (x != y) {
            return x < y ? 1U : 3U;
        }
    }
    return left == right ? 2U : left < right ? 1U : 3U;
}
static bool windows_call(System *io, const Function *f, const Word *args, Word *result) {
    Storage *s = io->storage;
    if (f->arity == 1 && !strcmp(f->name, "GetStdHandle") && !strcmp(f->result.name, "isize")) {
        const uint64_t stream = UINT64_C(0xfffffff6) - number(s, args[0]);
        result->bits = stream <= 2 ? stream : UINT64_MAX;
        return true;
    }
    if (strcmp(f->result.name, "i32") != 0) {
        return false;
    }
    if (f->arity == 2 && !strcmp(f->name, "GetConsoleMode")) {
        result->bits = 0;
        return true;
    }
    if (f->arity != 5) {
        return false;
    }
    if (!strcmp(f->name, "CompareStringOrdinal")) {
        result->bits = compare_units(s, args);
        return true;
    }
    uint64_t count = 0;
    if (!strcmp(f->name, "WriteFile")) {
        count = stream_write(io, args);
    } else if (!strcmp(f->name, "ReadFile")) {
        count = stream_read(io, args);
    } else {
        return false;
    }
    result->bits = count <= UINT32_MAX;
    if (result->bits) {
        const Cells at = access_memory(s, args[3], (Layout){4, 4}, MODIFY);
        if (!s->fault) {
            put_number(at, 4, count);
        }
    }
    return true;
}
bool answer_call(System *io, const Function *f, const Word *args, Word *result) {
    if (f->intrinsic == SYSCALL) {
        return io->program->target.os == OS_LINUX && linux_call(io, args, result);
    }
    if (io->program->target.os == OS_MACOS) {
        return mac_call(io, f, args, result);
    }
    return io->program->target.os == OS_WINDOWS && windows_call(io, f, args, result);
}
