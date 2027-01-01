(* 草稿：以下預期行為由 AI 起草，尚待使用者確認，不代表已認可的規格。 *)

TEST '急停警報鎖住，迴路恢復後按異常復歸才解除'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := FALSE);
  ASSERT_TRUE(w.error_estop);
  ASSERT_EQ(w.at_state, 4);
  ASSERT_FALSE(w.stn_ena_run);
  w(man_reset := TRUE);
  ASSERT_TRUE(w.error_estop);
  w(estop_ok := TRUE);
  ASSERT_TRUE(w.error_estop);
  w(man_reset := FALSE);
  ASSERT_TRUE(w.error_estop);
  w(man_reset := TRUE);
  ASSERT_FALSE(w.error_estop);
  ASSERT_TRUE(w.stn_cmd_reset);
  ASSERT_EQ(w.at_state, 0);
  w();
  ASSERT_FALSE(w.stn_cmd_reset);
END_TEST

TEST '在原點才能啟動，連續循環直到循環停止'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, man_start := TRUE);
  ASSERT_EQ(w.at_state, 0);
  w(man_start := FALSE, stn_at_home := TRUE);
  w(man_start := TRUE);
  ASSERT_EQ(w.at_state, 2);
  ASSERT_TRUE(w.at_running);
  ASSERT_TRUE(w.stn_cmd_start);
  ASSERT_TRUE(w.stn_ena_run);
  w(stn_at_running := TRUE);
  ASSERT_FALSE(w.stn_cmd_start);
  ASSERT_EQ(w.at_state, 2);
  w(stn_at_running := FALSE);
  ASSERT_EQ(w.at_state, 2);
  ASSERT_TRUE(w.stn_cmd_start);
  w(stn_at_running := TRUE, man_cycle_stop := TRUE);
  ASSERT_EQ(w.at_state, 2);
  ASSERT_TRUE(w.at_stopping);
  w(man_cycle_stop := FALSE);
  ASSERT_TRUE(w.at_stopping);
  w(stn_at_running := FALSE);
  ASSERT_EQ(w.at_state, 0);
  ASSERT_FALSE(w.stn_cmd_start);
  ASSERT_FALSE(w.at_stopping);
  w();
  ASSERT_EQ(w.at_state, 0);
END_TEST

TEST '暫停中要求循環停止，繼續後做完才停'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, stn_at_home := TRUE, man_start := TRUE);
  w(man_start := FALSE, stn_at_running := TRUE, man_pause := TRUE);
  w(man_cycle_stop := TRUE);
  ASSERT_EQ(w.at_state, 3);
  ASSERT_TRUE(w.at_stopping);
  w(man_cycle_stop := FALSE, man_start := TRUE);
  ASSERT_EQ(w.at_state, 2);
  w(stn_at_running := FALSE);
  ASSERT_EQ(w.at_state, 0);
END_TEST

TEST '暫停後以啟動繼續，立即停止則中斷'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, stn_at_home := TRUE, man_start := TRUE);
  w(man_start := FALSE, stn_at_running := TRUE, man_pause := TRUE);
  ASSERT_EQ(w.at_state, 3);
  ASSERT_TRUE(w.stn_cmd_hold);
  ASSERT_TRUE(w.stn_ena_run);
  ASSERT_FALSE(w.at_running);
  w(man_pause := FALSE, man_start := TRUE);
  ASSERT_EQ(w.at_state, 2);
  ASSERT_FALSE(w.stn_cmd_hold);
  ASSERT_FALSE(w.stn_cmd_start);
  w(man_stop := TRUE);
  ASSERT_EQ(w.at_state, 0);
  ASSERT_FALSE(w.stn_ena_run);
  w(man_stop := FALSE);
  ASSERT_EQ(w.at_state, 0);
END_TEST

TEST '原點復歸到位後回停止'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, man_home := TRUE);
  ASSERT_EQ(w.at_state, 1);
  ASSERT_TRUE(w.stn_cmd_home);
  w(stn_at_home := TRUE);
  ASSERT_EQ(w.at_state, 0);
  ASSERT_FALSE(w.stn_cmd_home);
END_TEST

TEST '只有停止時能進手動，手動時不能啟動'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, stn_at_home := TRUE, man_start := TRUE);
  w(stn_at_running := TRUE, man_start := FALSE, man_manual := TRUE);
  ASSERT_EQ(w.at_state, 2);
  ASSERT_FALSE(w.stn_ena_man);
  w(man_stop := TRUE, stn_at_running := FALSE);
  w(man_stop := FALSE);
  ASSERT_EQ(w.at_state, 5);
  ASSERT_FALSE(w.stn_ena_man);
  w(man_heartbeat := TRUE);
  ASSERT_TRUE(w.stn_ena_man);
  ASSERT_FALSE(w.stn_ena_run);
  w(man_start := TRUE);
  ASSERT_EQ(w.at_state, 5);
  ASSERT_FALSE(w.stn_cmd_start);
  w(man_manual := FALSE);
  ASSERT_EQ(w.at_state, 0);
  ASSERT_FALSE(w.stn_ena_man);
END_TEST

TEST '站異常進入異常狀態，異常清除後回停止'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, stn_at_home := TRUE, man_start := TRUE);
  w(stn_at_running := TRUE, stn_error_fault := TRUE);
  ASSERT_EQ(w.at_state, 4);
  ASSERT_FALSE(w.stn_ena_run);
  ASSERT_FALSE(w.error_estop);
  w(stn_error_fault := FALSE, stn_at_running := FALSE);
  ASSERT_EQ(w.at_state, 0);
END_TEST

TEST '心跳中斷 2 秒即關閉手動動作，恢復後才開放'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, man_manual := TRUE);
  ASSERT_FALSE(w.at_comm_ok);
  w(man_heartbeat := TRUE);
  ASSERT_TRUE(w.at_comm_ok);
  ASSERT_TRUE(w.stn_ena_man);
  w();
  ADVANCE_TIME(1900000000);
  w();
  ASSERT_TRUE(w.stn_ena_man);
  ADVANCE_TIME(200000000);
  w();
  ASSERT_FALSE(w.at_comm_ok);
  ASSERT_FALSE(w.stn_ena_man);
  ASSERT_EQ(w.at_state, 5);
  w(man_heartbeat := FALSE);
  ASSERT_TRUE(w.at_comm_ok);
  ASSERT_TRUE(w.stn_ena_man);
END_TEST

TEST '心跳中斷不影響自動流程'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, stn_at_home := TRUE, man_start := TRUE);
  w(man_start := FALSE, stn_at_running := TRUE);
  ADVANCE_TIME(3000000000);
  w();
  ASSERT_FALSE(w.at_comm_ok);
  ASSERT_EQ(w.at_state, 2);
  ASSERT_TRUE(w.stn_ena_run);
END_TEST
