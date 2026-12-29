// 多人 3D 鑑賞大廳（WebRTC P2P + 同機多分頁即時連線）
// WASD / 方向鍵 / 手把搖桿漫步大廳、Space 跳躍、拖拉旋轉鏡頭、1~7 切換渲染風格！
global room = "gallery-01"
global mode = "lit"

sprite GalleryHall {
    when start {
        set_background(14, 18, 28)
        set_render_mode("lit")
        set_input_mode("orbit")
        camera3d_pos(0, 3.6, 8.2)
        camera3d_look(0, 0.4, 0)
        camera3d_fov(52)
        light3d(6, 10, 7, 1.2)
        net_join(room)
        set_mesh("plane")
        set_pos3d(0, -1.2, 0)
        set_scale3d(6.5, 1, 6.5)
        set_color(34, 42, 60)
    }

    when key "1" { mode = "lit"       set_render_mode("lit")       play_sound("click") }
    when key "2" { mode = "toon"      set_render_mode("toon")      play_sound("click") }
    when key "3" { mode = "wireframe" set_render_mode("wireframe") play_sound("click") }
    when key "4" { mode = "flat"      set_render_mode("flat")      play_sound("click") }
    when key "5" { mode = "normal"    set_render_mode("normal")    play_sound("click") }
    when key "6" { mode = "unlit"     set_render_mode("unlit")     play_sound("click") }
    when key "7" { mode = "points"    set_render_mode("points")    play_sound("click") }
    when key "e" { net_emote("👏")    play_sound("chime") }
}

sprite Pedestal {
    when start {
        set_mesh("cylinder")
        set_pos3d(0, -0.75, 0)
        set_scale3d(1.6, 0.65, 1.6)
        set_color(58, 68, 92)
    }
}

sprite CenterExhibit {
    when start {
        set_mesh("torus")
        set_pos3d(0, 0.85, 0)
        set_scale3d(1.15, 1.15, 1.15)
        set_color(85, 200, 255)
    }

    when tick {
        rotate3d(18 * dt(), 48 * dt(), 0)
        set_pos3d(0, 0.85 + sin(time() * 110) * 0.12, 0)
    }
}

sprite MyAvatar {
    var speed = 3.2

    when start {
        set_mesh("cylinder")
        set_pos3d(0, -0.55, 3.2)
        set_scale3d(0.55, 0.9, 0.55)
        set_color(76, 181, 255)
    }

    when tick {
        var mx = axis("move_x")
        var my = axis("move_y")
        var nx = clamp(x3d() + mx * speed * dt(), -5.2, 5.2)
        var nz = clamp(z3d() - my * speed * dt(), -5.2, 5.2)
        var ny = -0.55
        if action_down("jump") {
            ny = -0.55 + abs(sin(time() * 280)) * 0.85
        }
        set_pos3d(nx, ny, nz)
        if abs(mx) > 0.05 or abs(my) > 0.05 {
            set_rot3d(0, atan2(mx, -my), 0)
        }
        net_sync_pos()
    }
}
