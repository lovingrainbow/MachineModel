// 測試包裝：子氣缸只以 struct 代替，由測試直接給回授（at_ext、at_ret、error_ext）。
FUNCTION_BLOCK wrap_fx_station
VAR_INPUT
    man_start : BOOL;
    man_stop : BOOL;
    cmd_reset : BOOL;
    ena_run : BOOL;
    cyl_at_ext : BOOL;
    cyl_at_ret : BOOL;
    cyl_error_ext : BOOL;
END_VAR
VAR_OUTPUT
    at_running : BOOL;
    count_done : DINT;
    error_fault : BOOL;
    cyl_cmd_ext : BOOL;
    cyl_cmd_ret : BOOL;
    cyl_cmd_reset : BOOL;
    cyl_ena_ext : BOOL;
END_VAR
VAR
    fb : fx_station;
    s : ST_fx_station;
    c : ST_fx_cylinder;
END_VAR

s.man_start := man_start;
s.man_stop := man_stop;
s.cmd_reset := cmd_reset;
s.ena_run := ena_run;
c.at_ext := cyl_at_ext;
c.at_ret := cyl_at_ret;
c.error_ext := cyl_error_ext;
fb(ctrl := s, cyl := c);
at_running := s.at_running;
count_done := s.count_done;
error_fault := s.error_fault;
cyl_cmd_ext := c.cmd_ext;
cyl_cmd_ret := c.cmd_ret;
cyl_cmd_reset := c.cmd_reset;
cyl_ena_ext := c.ena_ext;
END_FUNCTION_BLOCK
