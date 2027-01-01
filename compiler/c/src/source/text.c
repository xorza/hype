#include "text.h"
#include "base/arena.h"
#include <stdlib.h>
#include <string.h>

char *copy_text(Arena *arena, Text text) {
    char *data = NEW(arena, char, text.length + 1);
    if (text.length) {
        memcpy(data, text.data, text.length);
    }
    data[text.length] = 0;
    return data;
}
bool same_text(Text a, Text b) {
    // An empty one may have no data, which `memcmp` takes from nobody.
    return a.length == b.length && (!a.length || !memcmp(a.data, b.data, a.length));
}
bool equals(Text text, const char *string) {
    return same_text(text, (Text){.data = string, .length = strlen(string)});
}
static unsigned trailing(unsigned char first) {
    if (first < 128) {
        return 0;
    }
    if (first < 194 || first > 244) {
        return 4;
    }
    if (first < 224) {
        return 1;
    }
    return first < 240 ? 2 : 3;
}

size_t utf8_length(Text text) {
    for (size_t i = 0; i < text.length;) {
        const size_t start = i;
        const unsigned char c = (unsigned char)text.data[i++];
        const unsigned n = trailing(c);
        if (n == 0) {
            continue;
        }
        if (n == 4 || text.length - i < n) {
            return start;
        }
        const unsigned char d = (unsigned char)text.data[i];
        if ((c == 224 && d < 160) || (c == 237 && d >= 160) || (c == 240 && d < 144) ||
            (c == 244 && d >= 144)) {
            return start;
        }
        for (unsigned j = 0; j < n; j++) {
            if (((unsigned char)text.data[i++] & 192U) != 128) {
                return start;
            }
        }
    }
    return text.length;
}
bool utf8_valid(Text text) {
    return utf8_length(text) == text.length;
}

uint32_t scalar(const char *input, size_t *offset) {
    const unsigned char c = (unsigned char)input[(*offset)++];
    if (c < 128) {
        return c;
    }
    const unsigned n = trailing(c);
    uint32_t value = c & (63U >> n);
    for (unsigned j = 0; j < n; j++) {
        value = value * 64 + ((unsigned char)input[(*offset)++] & 63U);
    }
    return value;
}

// Unicode White_Space, as in core.character.
bool white_space(uint32_t ch) {
    return (ch >= '\t' && ch <= '\r') || ch == ' ' || ch == 0x85 || ch == 0xa0 || ch == 0x1680 ||
           (ch >= 0x2000 && ch <= 0x200a) || ch == 0x2028 || ch == 0x2029 || ch == 0x202f ||
           ch == 0x205f || ch == 0x3000;
}
bool direction(uint32_t code) {
    return (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069);
}
bool hidden(uint32_t code) {
    return code < 32 || (code >= 127 && code < 160) || code == 0xfeff || direction(code);
}

static char *extend(Buffer *out, size_t n) {
    if (n > SIZE_MAX - out->length) {
        longjmp(out->arena->memory->exhausted, 1);
    }
    const size_t end = out->length + n;
    if (end > out->capacity) {
        size_t cap = out->capacity ? out->capacity : 32;
        while (cap < end && cap <= SIZE_MAX / 2) {
            cap *= 2;
        }
        if (cap < end) {
            cap = end;
        }
        char *data = NEW(out->arena, char, cap);
        if (out->length) {
            memcpy(data, out->data, out->length);
        }
        out->data = data;
        out->capacity = cap;
    }
    char *start = out->data + out->length;
    out->length = end;
    return start;
}
void append(Buffer *out, Text text) {
    if (text.length) {
        memcpy(extend(out, text.length), text.data, text.length);
    }
}
void write_scalar(Buffer *out, uint32_t code) {
    if (code < 128) {
        repeat(out, (char)code, 1);
        return;
    }
    const unsigned extra = code < 0x800 ? 1 : code < 0x10000 ? 2 : 3;
    char bytes[4] = {0};
    for (unsigned i = extra; i; i--) {
        bytes[i] = (char)(0x80U | (code & 63U));
        code >>= 6U;
    }
    bytes[0] = (char)((0xffU << (7 - extra)) | code);
    append(out, (Text){.data = bytes, .length = extra + 1});
}
void write_string(Buffer *out, const char *string) {
    append(out, (Text){.data = string, .length = strlen(string)});
}
static int by_bytes(const void *left, const void *right) {
    const Buffer *a = left, *b = right;
    const size_t shared = a->length < b->length ? a->length : b->length;
    const int order = shared ? memcmp(a->data, b->data, shared) : 0;
    return order ? order : (a->length > b->length) - (a->length < b->length);
}
void append_sorted(Buffer *out, Buffer *texts, size_t count) {
    qsort(texts, count, sizeof *texts, by_bytes);
    for (size_t i = 0; i < count; ++i) {
        append(out, (Text){.data = texts[i].data, .length = texts[i].length});
    }
}
void repeat(Buffer *out, int byte, size_t count) {
    if (count) {
        memset(extend(out, count), byte, count);
    }
}
void decimal(Buffer *out, size_t value) {
    char digits[3 * sizeof(size_t)] = {0};
    size_t i = sizeof digits;
    do {
        digits[--i] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    append(out, (Text){.data = digits + i, .length = sizeof digits - i});
}
const char *numeral(Arena *arena, size_t value) {
    Buffer out = {.arena = arena};
    decimal(&out, value);
    repeat(&out, 0, 1);
    return out.data;
}
void hex_code(Buffer *out, uint32_t code) {
    const size_t count = code < 0x10000 ? 4 : code < 0x100000 ? 5 : 6;
    char *digits = extend(out, count);
    for (size_t i = count; i > 0; --i) {
        digits[i - 1] = "0123456789ABCDEF"[code % 16];
        code /= 16;
    }
}

// The bytes of the character that starts at `pos`, or of the part of one that is there: 1 of a byte
// that none starts with. https://encoding.spec.whatwg.org/#utf-8-decoder
static size_t character_size(Text text, size_t pos) {
    const unsigned first = (unsigned char)text.data[pos];
    const size_t most = first < 0xc2 || first > 0xf4 ? 1U : 1U + trailing((unsigned char)first);
    // Past these a character is written longer than it needs, is half of a pair, or is past the
    // last.
    unsigned low = first == 0xe0 ? 0xa0 : first == 0xf0 ? 0x90 : 0x80;
    unsigned high = first == 0xed ? 0x9f : first == 0xf4 ? 0x8f : 0xbf;
    size_t size = 1;
    while (size < most && size < text.length - pos) {
        const unsigned next = (unsigned char)text.data[pos + size];
        if (next < low || next > high) {
            break;
        }
        ++size;
        low = 0x80;
        high = 0xbf;
    }
    return size;
}

void append_visible(Buffer *out, Text text, const char *tab) {
    for (size_t pos = 0; pos < text.length;) {
        const size_t start = pos, size = character_size(text, pos);
        if (!utf8_valid((Text){.data = text.data + pos, .length = size})) {
            write_scalar(out, 0xfffd);
            pos += size;
            continue;
        }
        const uint32_t code = scalar(text.data, &pos);
        if (code == '\t' && tab) {
            write_string(out, tab);
        } else if (hidden(code)) {
            write_string(out, "\\u{");
            hex_code(out, code);
            write_string(out, "}");
        } else {
            append(out, (Text){.data = text.data + start, .length = pos - start});
        }
    }
}

const char *combine(Arena *arena, const char *const *parts, size_t count) {
    size_t size = 1;
    for (size_t i = 0; i < count; ++i) {
        const size_t length = strlen(parts[i]);
        if (length > SIZE_MAX - size) {
            longjmp(arena->memory->exhausted, 1);
        }
        size += length;
    }
    Buffer out = {.arena = arena, .data = NEW(arena, char, size), .capacity = size};
    for (size_t i = 0; i < count; ++i) {
        write_string(&out, parts[i]);
    }
    repeat(&out, 0, 1);
    return out.data;
}
