FUNCTION_BLOCK cylinder_single_0lim
VAR_OUTPUT
    valve : BOOL;
END_VAR
VAR_IN_OUT
    ctrl : ST_cylinder_single_0lim;
END_VAR
VAR
    req_on : BOOL;
    req_off : BOOL;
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

// 單動閥僅在有明確切換請求時切換；停止、通訊中斷與初始化皆保持目前輸出。
IF req_on THEN
    valve := TRUE;
ELSIF req_off THEN
    valve := FALSE;
END_IF;

// 無感測器：兩端皆以時間估算到位，沒有警報，無法偵測卡住。
tmr_on(IN := valve, PT := INT_TO_TIME(ctrl.par_on_time));
tmr_off(IN := NOT valve, PT := INT_TO_TIME(ctrl.par_off_time));
ctrl.at_on := tmr_on.Q;
ctrl.at_off := tmr_off.Q;
END_FUNCTION_BLOCK
