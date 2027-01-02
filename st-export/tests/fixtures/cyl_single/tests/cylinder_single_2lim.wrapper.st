// 測試包裝：TEST 區塊直接呼叫 FB 時 VAR_IN_OUT 不寫回，所以經由此 FB 呼叫。
FUNCTION_BLOCK wrap_cylinder_single_2lim
VAR_INPUT
    lim_on : BOOL;
    lim_off : BOOL;
    cmd_on : BOOL;
    cmd_off : BOOL;
    cmd_reset : BOOL;
    ena_on : BOOL;
    ena_off : BOOL;
    ena_man : BOOL;
    man_on : BOOL;
    man_off : BOOL;
    par_on_time : INT;
    par_off_time : INT;
END_VAR
VAR_OUTPUT
    valve : BOOL;
    at_on : BOOL;
    at_off : BOOL;
    error_on : BOOL;
    error_off : BOOL;
END_VAR
VAR
    fb : cylinder_single_2lim;
    s : ST_cylinder_single_2lim;
END_VAR

s.cmd_on := cmd_on;
s.cmd_off := cmd_off;
s.cmd_reset := cmd_reset;
s.ena_on := ena_on;
s.ena_off := ena_off;
s.ena_man := ena_man;
s.man_on := man_on;
s.man_off := man_off;
s.par_on_time := par_on_time;
s.par_off_time := par_off_time;
fb(lim_on := lim_on, lim_off := lim_off, ctrl := s, valve => valve);
at_on := s.at_on;
at_off := s.at_off;
error_on := s.error_on;
error_off := s.error_off;
END_FUNCTION_BLOCK
