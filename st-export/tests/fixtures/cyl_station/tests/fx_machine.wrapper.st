// 測試包裝：子站只以 struct 代替，由測試直接給回授。
FUNCTION_BLOCK wrap_fx_machine
VAR_INPUT
    estop_ok : BOOL;
    man_start : BOOL;
    man_stop : BOOL;
    man_cycle_stop : BOOL;
    man_pause : BOOL;
    man_home : BOOL;
    man_reset : BOOL;
    man_manual : BOOL;
    stn_at_running : BOOL;
    stn_at_home : BOOL;
    stn_error_fault : BOOL;
END_VAR
VAR_OUTPUT
    at_state : INT;
    at_running : BOOL;
    at_stopping : BOOL;
    error_estop : BOOL;
    stn_ena_run : BOOL;
    stn_ena_man : BOOL;
    stn_cmd_start : BOOL;
    stn_cmd_home : BOOL;
    stn_cmd_hold : BOOL;
    stn_cmd_reset : BOOL;
END_VAR
VAR
    fb : fx_machine;
    s : ST_fx_machine;
    st : ST_fx_station;
END_VAR

s.man_start := man_start;
s.man_stop := man_stop;
s.man_cycle_stop := man_cycle_stop;
s.man_pause := man_pause;
s.man_home := man_home;
s.man_reset := man_reset;
s.man_manual := man_manual;
st.at_running := stn_at_running;
st.at_home := stn_at_home;
st.error_fault := stn_error_fault;
fb(estop_ok := estop_ok, ctrl := s, stn := st);
at_state := s.at_state;
at_running := s.at_running;
at_stopping := s.at_stopping;
error_estop := s.error_estop;
stn_ena_run := st.ena_run;
stn_ena_man := st.ena_man;
stn_cmd_start := st.cmd_start;
stn_cmd_home := st.cmd_home;
stn_cmd_hold := st.cmd_hold;
stn_cmd_reset := st.cmd_reset;
END_FUNCTION_BLOCK
