// 測試包裝：子站只以 struct 代替。
FUNCTION_BLOCK wrap_fx_machine
VAR_INPUT
    estop_ok : BOOL;
    man_reset : BOOL;
    stn_at_running : BOOL;
END_VAR
VAR_OUTPUT
    at_running : BOOL;
    error_estop : BOOL;
    stn_ena_run : BOOL;
    stn_cmd_reset : BOOL;
END_VAR
VAR
    fb : fx_machine;
    s : ST_fx_machine;
    st : ST_fx_station;
END_VAR

s.man_reset := man_reset;
st.at_running := stn_at_running;
fb(estop_ok := estop_ok, ctrl := s, stn := st);
at_running := s.at_running;
error_estop := s.error_estop;
stn_ena_run := st.ena_run;
stn_cmd_reset := st.cmd_reset;
END_FUNCTION_BLOCK
