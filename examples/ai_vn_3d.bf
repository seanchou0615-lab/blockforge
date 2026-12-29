// AI 互動 NPC + 3D 夥伴範例
// 預設使用離線模擬 AI（免金鑰），可在「AI 接口」分頁切換成 Gemini / OpenAI / Ollama！
global mood = "友善"

sprite Companion3D {
    when start {
        set_background(16, 20, 34)
        set_render_mode("toon")
        set_input_mode("orbit")
        camera3d_pos(0, 1.4, 4.6)
        camera3d_look(0, 0.1, 0)
        set_mesh("torus")
        set_pos3d(0, 0.45, 0)
        set_scale3d(1.1, 1.1, 1.1)
        set_color(90, 205, 255)
    }

    when tick {
        rotate3d(20 * dt(), 48 * dt(), 15 * dt())
        set_pos3d(0, 0.45 + sin(time() * 120) * 0.12, 0)
    }
}

sprite AiDirector {
    when start {
        hide()
        say("AI 導航員", "你好！我是結合 3D 卡通渲染與 AI 接口的互動夥伴。點擊舞台或按 Space 開始向 AI 發問！")
        wait until dialog_done()

        choice(["請 AI 為我設計一段太空冒險開場白", "請 AI 給我一個 3D 關卡點子", "請 AI 切換不同渲染風格並介紹"])
        wait until choice_result() >= 0

        if choice_result() == 0 {
            say("系統", "正在呼叫 AI 接口思考中…")
            ai_ask("你是中文奇幻與科幻遊戲劇本作家，回答精簡在 45 字內。", "寫一段令人熱血沸騰的太空探索視覺小說開場白。")
        } else if choice_result() == 1 {
            say("系統", "正在呼叫 AI 接口思考中…")
            ai_ask("你是 3D 獨立遊戲設計師，回答精簡在 45 字內。", "推薦一個結合重力反轉與跳躍的 3D 關卡機關點子。")
        } else {
            set_render_mode("wireframe")
            say("系統", "已切換成 3D 線框模式，正在呼叫 AI…")
            ai_ask("你是圖形渲染工程師，回答精簡在 45 字內。", "用一句話介紹 3D 線框渲染與卡通著色的視覺差別。")
        }

        wait until ai_done()
        play_sound("chime")
        say("AI 導航員", ai_result())
        wait until dialog_done()
    }
}
