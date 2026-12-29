// 3D 渲染展廳（支援滑鼠軌道拖拉、滾輪縮放、WASD / 手把搖桿、1~7 切換渲染模式！）
// 到左側「素材 / Blender 模型」分頁拖放 .glb / .obj / .stl 即可即時替換主模型
global mode = "lit"

sprite Stage3D {
    when start {
        set_background(14, 18, 28)
        set_render_mode("lit")
        set_input_mode("orbit")
        camera3d_pos(0, 2.4, 6.2)
        camera3d_look(0, 0.2, 0)
        camera3d_fov(52)
        light3d(5, 8, 6, 1.15)
        set_mesh("plane")
        set_pos3d(0, -1.2, 0)
        set_scale3d(4.5, 1, 4.5)
        set_color(38, 48, 68)
    }

    when key "1" { mode = "lit"       set_render_mode("lit")       play_sound("click") }
    when key "2" { mode = "toon"      set_render_mode("toon")      play_sound("click") }
    when key "3" { mode = "wireframe" set_render_mode("wireframe") play_sound("click") }
    when key "4" { mode = "flat"      set_render_mode("flat")      play_sound("click") }
    when key "5" { mode = "normal"    set_render_mode("normal")    play_sound("click") }
    when key "6" { mode = "unlit"     set_render_mode("unlit")     play_sound("click") }
    when key "7" { mode = "points"    set_render_mode("points")    play_sound("click") }
}

sprite HeroModel {
    when start {
        set_mesh("torus")
        set_pos3d(0, 0.35, 0)
        set_scale3d(1.25, 1.25, 1.25)
        set_color(75, 185, 255)
    }

    when tick {
        rotate3d(24 * dt(), 52 * dt(), 0)
        // 統一輸入接口：鍵盤 WASD / 方向鍵 / 手把左搖桿 / 觸控虛擬搖桿皆可控制
        move3d(axis("move_x") * 2.8 * dt(), 0, -axis("move_y") * 2.8 * dt())
        if action_down("jump") {
            set_pos3d(x3d(), 0.35 + abs(sin(time() * 240)) * 0.9, z3d())
        }
    }
}

sprite OrbitCube {
    when start {
        set_mesh("cube")
        set_color(245, 120, 90)
        set_scale3d(0.75, 0.75, 0.75)
    }

    when tick {
        var a = time() * 55
        set_pos3d(cos(a) * 2.4, 0.4 + sin(a * 2) * 0.35, sin(a) * 2.4)
        rotate3d(40 * dt(), 70 * dt(), 25 * dt())
    }
}

sprite OrbitPyramid {
    when start {
        set_mesh("pyramid")
        set_color(95, 225, 155)
        set_scale3d(0.85, 0.85, 0.85)
    }

    when tick {
        var a = time() * 55 + 180
        set_pos3d(cos(a) * 2.4, 0.25, sin(a) * 2.4)
        rotate3d(0, -65 * dt(), 0)
    }
}
