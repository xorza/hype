#pragma once
#include "source/text.h"
#include "syntax/token.h"

void decode_piece(Syntax *s, const Token *token, Buffer *out);
void lex(Syntax *s);
// Whether a line may end after `k`, which ends a statement there.
bool ends_statement(Kind k);
// Whether `suffix` names an integer type, `u8` or `isize`.
bool int_suffix(Text suffix);
