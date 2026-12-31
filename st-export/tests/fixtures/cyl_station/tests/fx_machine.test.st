(* 草稿：以下預期行為由 AI 起草，尚待使用者確認，不代表已認可的規格。 *)

TEST '緊急停止時警報並取消站的允許'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := FALSE);
  ASSERT_TRUE(w.error_estop);
  ASSERT_FALSE(w.stn_ena_run);
  w(estop_ok := TRUE);
  ASSERT_FALSE(w.error_estop);
  ASSERT_TRUE(w.stn_ena_run);
END_TEST

TEST '復歸往下傳、運轉狀態往上傳'
  VAR w : wrap_fx_machine; END_VAR
  w(estop_ok := TRUE, man_reset := TRUE, stn_at_running := TRUE);
  ASSERT_TRUE(w.stn_cmd_reset);
  ASSERT_TRUE(w.at_running);
END_TEST
