FUNCTION_BLOCK fx_machine
VAR_INPUT
    estop_ok : BOOL;
END_VAR
VAR_IN_OUT
    ctrl : ST_fx_machine;
    stn : ST_fx_station;
END_VAR
VAR
    state : INT;         // 0 停止、1 原點復歸、2 自動、3 暫停、4 異常、5 手動
    stop_req : BOOL;     // 已要求循環停止，等本次循環完成
    start_prev : BOOL;
    pause_prev : BOOL;
    home_prev : BOOL;
    reset_prev : BOOL;
    start_edge : BOOL;
    pause_edge : BOOL;
    home_edge : BOOL;
    reset_edge : BOOL;
END_VAR

// 指令只認上升緣：按住不放不會重複動作，也不會在急停解除時自動復歸。
start_edge := ctrl.man_start AND NOT start_prev;
pause_edge := ctrl.man_pause AND NOT pause_prev;
home_edge := ctrl.man_home AND NOT home_prev;
reset_edge := ctrl.man_reset AND NOT reset_prev;
start_prev := ctrl.man_start;
pause_prev := ctrl.man_pause;
home_prev := ctrl.man_home;
reset_prev := ctrl.man_reset;

// 急停警報鎖住；迴路恢復正常後，還要按異常復歸才解除。
IF NOT estop_ok THEN
    ctrl.error_estop := TRUE;
ELSIF reset_edge THEN
    ctrl.error_estop := FALSE;
END_IF;
stn.cmd_reset := reset_edge;
stn.cmd_start := FALSE;

IF ctrl.error_estop OR stn.error_fault THEN
    state := 4;
ELSIF state = 4 THEN
    state := 0;
ELSIF state = 5 THEN
    IF NOT ctrl.man_manual THEN
        state := 0;
    END_IF;
ELSIF ctrl.man_stop THEN
    state := 0;
ELSIF state = 0 THEN
    IF ctrl.man_manual THEN
        state := 5;
    ELSIF home_edge THEN
        state := 1;
    ELSIF start_edge AND stn.at_home THEN
        // 不在原點時不啟動，須先原點復歸。
        stn.cmd_start := TRUE;
        state := 2;
    END_IF;
ELSIF state = 1 THEN
    IF stn.at_home THEN
        state := 0;
    END_IF;
ELSIF state = 2 THEN
    IF pause_edge THEN
        state := 3;
    ELSIF NOT stn.at_running THEN
        // 一次循環完成：有循環停止要求就停，否則接著下一次循環。
        IF stop_req OR ctrl.man_cycle_stop THEN
            state := 0;
        ELSE
            stn.cmd_start := TRUE;
        END_IF;
    END_IF;
ELSIF state = 3 THEN
    IF start_edge THEN
        state := 2;
    END_IF;
END_IF;

// 循環停止要求保持到停下為止；暫停中也可以要求，繼續後做完該次循環才停。
stop_req := (stop_req OR ctrl.man_cycle_stop) AND (state = 2 OR state = 3);

stn.ena_run := state = 1 OR state = 2 OR state = 3;
stn.ena_man := state = 5;
stn.cmd_home := state = 1;
stn.cmd_hold := state = 3;
ctrl.at_state := state;
ctrl.at_running := state = 2;
ctrl.at_stopping := stop_req;
END_FUNCTION_BLOCK
