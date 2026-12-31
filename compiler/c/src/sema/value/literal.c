#include "literal.h"
#include "decimal.h"
#include "integer.h"
#include "sema/program/ty.h"
#include "source/source.h"
#include "source/text.h"
#include <stdio.h>
#include <stdlib.h>

static void escaped(Buffer *out, uint32_t code, char quote) {
    if (code == (uint32_t)quote) {
        repeat(out, '\\', 1);
        repeat(out, quote, 1);
        return;
    }
    switch (code) {
    case '\0':
        write_string(out, "\\0");
        break;
    case '\t':
        write_string(out, "\\t");
        break;
    case '\r':
        write_string(out, "\\r");
        break;
    case '\n':
        write_string(out, "\\n");
        break;
    case '\\':
        write_string(out, "\\\\");
        break;
    default:
        if (hidden(code) || !cells(code)) {
            char s[12] = {0};
            const int n = snprintf(s, sizeof s, "\\u{%x}", (unsigned)code);
            if (n < 0 || (size_t)n >= sizeof s) {
                abort();
            }
            write_string(out, s);
        } else {
            write_scalar(out, code);
        }
    }
}

void show_text(Buffer *out, Text text) {
    repeat(out, '"', 1);
    for (size_t i = 0; i < text.length;) {
        const uint32_t code = scalar(text.data, &i);
        if (code == '$' && i < text.length && text.data[i] == '{') {
            repeat(out, '\\', 1);
        }
        escaped(out, code, '"');
    }
    repeat(out, '"', 1);
}

void show_literal(Buffer *out, Type type, uint64_t bits) {
    switch (type.kind) {
    case UNIT:
        write_string(out, "()");
        break;
    case BOOLEAN:
        write_string(out, bits ? "true" : "false");
        break;
    case CHARACTER:
        repeat(out, '\'', 1);
        escaped(out, (uint32_t)bits, '\'');
        repeat(out, '\'', 1);
        break;
    case FLOAT:
        show_float(out, type.bits, bits);
        break;
    case SIGNED:
    case UNSIGNED:
        if (negative(type, bits)) {
            repeat(out, '-', 1);
            bits = (0 - bits) & mask_of(type);
        }
        decimal(out, (size_t)bits);
        break;
    default:
        abort();
    }
}
