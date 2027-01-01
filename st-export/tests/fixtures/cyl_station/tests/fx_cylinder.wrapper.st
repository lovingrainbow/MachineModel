// 測試包裝：TEST 區塊直接呼叫 FB 時 VAR_IN_OUT 不寫回，所以經由此 FB 呼叫。
FUNCTION_BLOCK wrap_fx_cylinder
VAR_INPUT
    lim_ext : BOOL;
    lim_ret : BOOL;
    cmd_ext : BOOL;
    cmd_ret : BOOL;
    cmd_reset : BOOL;
    ena_ext : BOOL;
    ena_ret : BOOL;
    ena_man : BOOL;
    man_ext : BOOL;
    man_ret : BOOL;
    par_ext_time : INT;
    par_ret_time : INT;
END_VAR
VAR_OUTPUT
    valve_ext : BOOL;
    valve_ret : BOOL;
    at_ext : BOOL;
    at_ret : BOOL;
    error_ext : BOOL;
    error_ret : BOOL;
END_VAR
VAR
    fb : fx_cylinder;
    s : ST_fx_cylinder;
END_VAR

s.cmd_ext := cmd_ext;
s.cmd_ret := cmd_ret;
s.cmd_reset := cmd_reset;
s.ena_ext := ena_ext;
s.ena_ret := ena_ret;
s.ena_man := ena_man;
s.man_ext := man_ext;
s.man_ret := man_ret;
s.par_ext_time := par_ext_time;
s.par_ret_time := par_ret_time;
fb(lim_ext := lim_ext, lim_ret := lim_ret, ctrl := s, valve_ext => valve_ext, valve_ret => valve_ret);
at_ext := s.at_ext;
at_ret := s.at_ret;
error_ext := s.error_ext;
error_ret := s.error_ret;
END_FUNCTION_BLOCK
