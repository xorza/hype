#pragma once
#include "sema/program/checked.h"

// Tells what is not the same for all threads of a group or a subgroup where it has to be, in each
// `gpu fn` that has nothing else wrong and leads to none that has. All of them are checked by now.
void tell_differing(Checked *checked);
