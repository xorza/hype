#pragma once
#include "sema/mir/paths.h"

typedef enum { CHECK_BODY, CHECK_ALTERNATIVES, DROP_CHOSEN } FlowStage;

void check_moves(Flow *flow, FlowStage stage);
