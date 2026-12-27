// 視覺小說範例（Visual Novel Demo）
// 按空白鍵 / Enter 或點擊推進對話，按數字鍵 1~2 或點擊選擇分支

global affection = 0

sprite Director {
    when start {
        set_background(28, 24, 38)
        hide()
        show_portrait("heroine_smile", "center")
        say("小夏", "終於把積木遊戲引擎跑起來了！你想先測試哪個模組？")
        wait until dialog_done()

        choice(["2D 彈幕與磚塊物理", "視覺小說分支劇情"])
        wait until choice_result() >= 0

        if choice_result() == 0 {
            affection += 1
            say("小夏", "選得好！用批次實例化（Instancing）一次畫幾千顆子彈也沒問題。")
        } else {
            affection += 2
            say("小夏", "對話、立繪、選項與存檔都直接內建在積木指令裡囉。")
        }
        wait until dialog_done()

        save("affection", str(affection))
        say("系統", "好感度已儲存：" + load("affection"))
        wait until dialog_done()
    }
}
