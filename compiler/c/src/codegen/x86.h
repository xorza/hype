#pragma once
#include "image.h"
#include "sema/program/checked.h"

bool x86_code(Emitter *e, const Checked *checked, const bool *reachable);
