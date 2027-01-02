FUNCTION_BLOCK cylinder_single_2lim
VAR_INPUT
    lim_on : BOOL;
    lim_off : BOOL;
END_VAR
VAR_OUTPUT
    valve : BOOL;
END_VAR
VAR_IN_OUT
    ctrl : ST_cylinder_single_2lim;
END_VAR
VAR
    req_on : BOOL;
    req_off : BOOL;
    moving_on : BOOL;
    moving_off : BOOL;
    tmr_on : TON;
    tmr_off : TON;
END_VAR

// 自動指令，或手動模式下的手動點動（pulse），且有允許條件；兩方向同時要求時都不切換。
req_on := (ctrl.cmd_on OR (ctrl.man_on AND ctrl.ena_man)) AND ctrl.ena_on;
req_off := (ctrl.cmd_off OR (ctrl.man_off AND ctrl.ena_man)) AND ctrl.ena_off;
IF req_on AND req_off THEN
    req_on := FALSE;
    req_off := FALSE;
END_IF;

// 單動閥僅在有明確切換請求且無警報時切換；停止、通訊中斷、初始化與異常復歸皆保持目前輸出。
IF NOT ctrl.error_on AND NOT ctrl.error_off THEN
    IF req_on THEN
        valve := TRUE;
        moving_on := NOT lim_on;
        moving_off := FALSE;
    ELSIF req_off THEN
        valve := FALSE;
        moving_off := NOT lim_off;
        moving_on := FALSE;
    END_IF;
END_IF;
IF lim_on THEN
    moving_on := FALSE;
END_IF;
IF lim_off THEN
    moving_off := FALSE;
END_IF;

// 動作中未到位超過設定時間即鎖住警報，但不自行切換閥。
tmr_on(IN := moving_on AND NOT ctrl.error_on, PT := INT_TO_TIME(ctrl.par_on_time));
tmr_off(IN := moving_off AND NOT ctrl.error_off, PT := INT_TO_TIME(ctrl.par_off_time));
IF tmr_on.Q THEN
    ctrl.error_on := TRUE;
    moving_on := FALSE;
END_IF;
IF tmr_off.Q THEN
    ctrl.error_off := TRUE;
    moving_off := FALSE;
END_IF;
IF ctrl.cmd_reset THEN
    ctrl.error_on := FALSE;
    ctrl.error_off := FALSE;
    moving_on := FALSE;
    moving_off := FALSE;
END_IF;

ctrl.at_on := lim_on AND NOT lim_off;
ctrl.at_off := lim_off AND NOT lim_on;
END_FUNCTION_BLOCK
