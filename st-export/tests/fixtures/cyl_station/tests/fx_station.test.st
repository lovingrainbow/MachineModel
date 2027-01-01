(* 草稿：以下預期行為由 AI 起草，尚待使用者確認，不代表已認可的規格。 *)

TEST '啟動後伸出再縮回，完成計數加一'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_TRUE(w.at_home);
  ASSERT_TRUE(w.cyl_ena_ext);
  w(cmd_start := TRUE);
  ASSERT_TRUE(w.at_running);
  ASSERT_TRUE(w.cyl_cmd_ext);
  ASSERT_FALSE(w.cyl_cmd_ret);
  w(cmd_start := FALSE, cyl_at_ret := FALSE, cyl_at_ext := TRUE);
  ASSERT_FALSE(w.cyl_cmd_ext);
  ASSERT_TRUE(w.cyl_cmd_ret);
  w(cyl_at_ext := FALSE, cyl_at_ret := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ret);
  ASSERT_EQ(w.count_done, 1);
END_TEST

TEST '氣缸不在縮回端時不啟動'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cmd_start := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ext);
END_TEST

TEST '取消允許即中斷流程，恢復後不續跑'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE, cmd_start := TRUE);
  ASSERT_TRUE(w.at_running);
  w(ena_run := FALSE, cmd_start := FALSE);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ext);
  w(ena_run := TRUE);
  ASSERT_FALSE(w.at_running);
  ASSERT_EQ(w.count_done, 0);
END_TEST

TEST '暫停時做完目前動作但不進下一步'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE, cmd_start := TRUE);
  w(cmd_start := FALSE, cmd_hold := TRUE, cyl_at_ret := FALSE);
  ASSERT_TRUE(w.cyl_cmd_ext);
  w(cyl_at_ext := TRUE);
  ASSERT_TRUE(w.cyl_cmd_ext);
  ASSERT_FALSE(w.cyl_cmd_ret);
  ASSERT_TRUE(w.at_running);
  w(cmd_hold := FALSE);
  ASSERT_TRUE(w.cyl_cmd_ret);
END_TEST

TEST '原點復歸縮回氣缸，不計數'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cmd_home := TRUE);
  ASSERT_TRUE(w.cyl_cmd_ret);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.at_home);
  w(cyl_at_ret := TRUE);
  ASSERT_TRUE(w.at_home);
  w(cmd_home := FALSE);
  ASSERT_FALSE(w.cyl_cmd_ret);
  ASSERT_EQ(w.count_done, 0);
END_TEST

TEST '手動只開放手動指令，不啟動流程'
  VAR w : wrap_fx_station; END_VAR
  w(ena_man := TRUE, cyl_at_ret := TRUE, cmd_start := TRUE);
  ASSERT_TRUE(w.cyl_ena_man);
  ASSERT_TRUE(w.cyl_ena_ext);
  ASSERT_FALSE(w.at_running);
END_TEST

TEST '氣缸警報使站停止並回報異常，復歸指令傳給氣缸'
  VAR w : wrap_fx_station; END_VAR
  w(ena_run := TRUE, cyl_at_ret := TRUE, cmd_start := TRUE);
  w(cyl_error_ext := TRUE);
  ASSERT_TRUE(w.error_fault);
  ASSERT_FALSE(w.at_running);
  ASSERT_FALSE(w.cyl_cmd_ext);
  w(cmd_reset := TRUE);
  ASSERT_TRUE(w.cyl_cmd_reset);
END_TEST
