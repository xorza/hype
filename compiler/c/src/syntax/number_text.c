#include "number_text.h"
#include "source/text.h"

static unsigned digit_value(char ch) {
    if (ch >= '0' && ch <= '9') {
        return (unsigned)(ch - '0');
    }
    if (ch >= 'a' && ch <= 'f') {
        return (unsigned)(ch - 'a') + 10;
    }
    if (ch >= 'A' && ch <= 'F') {
        return (unsigned)(ch - 'A') + 10;
    }
    return 16;
}

NumberText number_text(Text written) {
    Text digits = written;
    unsigned radix = 10;
    if (digits.length >= 2 && digits.data[0] == '0') {
        if (digits.data[1] == 'x') {
            radix = 16;
        }
        if (digits.data[1] == 'o') {
            radix = 8;
        }
        if (digits.data[1] == 'b') {
            radix = 2;
        }
    }
    if (radix != 10) {
        digits.data += 2;
        digits.length -= 2;
    }
    Text suffix = {.data = "", .length = 0};
    for (size_t i = digits.length; i > 0; i--) {
        if (digits.data[i - 1] != '_') {
            continue;
        }
        const char *rest = digits.data + i;
        if (*rest == 'i' || *rest == 'u' || (*rest == 'f' && radix == 10)) {
            suffix = (Text){.data = rest, .length = digits.length - i};
            digits.length = i - 1;
        }
        break;
    }
    return (NumberText){.digits = digits, .suffix = suffix, .radix = radix};
}

bool whole_number(NumberText number, uint64_t limit, uint64_t *value) {
    uint64_t whole = 0;
    for (size_t i = 0; i < number.digits.length; ++i) {
        const char ch = number.digits.data[i];
        if (ch == '_') {
            continue;
        }
        const unsigned digit = digit_value(ch);
        if (digit > limit || whole > (limit - digit) / number.radix) {
            return false;
        }
        whole = whole * number.radix + digit;
    }
    *value = whole;
    return true;
}
