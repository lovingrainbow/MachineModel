(* 草稿：以下預期行為由 AI 起草，尚待使用者確認，不代表已認可的規格。 *)

TEST '啟動後伸出再縮回，完成計數加一'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_TRUE(w.cyl_ena_ext);
  w(man_start := TRUE);
  ASSERT_TRUE(w.at_running);
  ASSERT_TRUE(w.cyl_cmd_ext);
  ASSERT_FALSE(w.cyl_cmd_ret);
  w(man_start := FALSE, cyl_at_ret := FALSE, cyl_at_ext := TRUE);
  ASSERT_FALSE(w.cyl_cmd_ext);
  ASSERT_TRUE(w.cyl_cmd_ret);
  w(cyl_at_ext := FALSE, cyl_at_ret := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ret);
  ASSERT_EQ(w.count_done, 1);
END_TEST

TEST '氣缸不在縮回端時不啟動'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, man_start := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ext);
END_TEST

TEST '停止中斷流程且按住啟動不重啟'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE, man_start := TRUE);
  ASSERT_TRUE(w.at_running);
  w(man_stop := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ext);
  w(man_stop := FALSE);
  ASSERT_FALSE(w.at_running);
  ASSERT_EQ(w.count_done, 0);
END_TEST

TEST '氣缸警報使站停止並回報異常，復歸指令傳給氣缸'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE, man_start := TRUE);
  w(cyl_error_ext := TRUE);
  ASSERT_TRUE(w.error_fault);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ext);
  w(cmd_reset := TRUE);
  ASSERT_TRUE(w.cyl_cmd_reset);
END_TEST
