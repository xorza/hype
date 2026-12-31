#pragma once
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

// The errors of a text as they print, and its tree.
void describe(Syntax *s, Grammar grammar, Buffer *out);
