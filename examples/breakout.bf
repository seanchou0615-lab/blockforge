// 2D 打磚塊範例（Breakout）
// 左右方向鍵或 A/D 移動擋板，空白鍵發球

global score = 0
global lives = 3

sprite Paddle {
    var speed = 420

    when start {
        set_background(18, 20, 28)
        set_shape("rect")
        set_size(120, 18)
        set_color(80, 175, 255)
        goto(0, -230)
    }

    when tick {
        var dir = 0
        if key_down("left") or key_down("a") {
            dir -= 1
        }
        if key_down("right") or key_down("d") {
            dir += 1
        }
        set_x(clamp(x() + dir * speed * dt(), -410, 410))
        set_text("Score: " + score + "  Lives: " + lives)
    }
}

sprite Ball {
    var active = false

    when start {
        set_shape("circle")
        set_size(16, 16)
        set_color(255, 220, 90)
        goto(0, -205)
        set_velocity(220, 300)
        active = true
    }

    when key "space" {
        if not active and lives > 0 {
            goto(0, -205)
            set_velocity(random(-220, 220), 300)
            active = true
        }
    }

    when tick {
        if not active {
            return
        }
        if touching_edge() {
            if y() - 8 <= -270 {
                active = false
                set_velocity(0, 0)
                lives -= 1
                print("Lost ball! Lives left: " + lives)
                return
            }
            bounce_on_edge()
        }
        if touching("Paddle") and vy() < 0 {
            set_velocity(vx(), abs(vy()))
        }
    }
}

sprite Brick {
    when start {
        hide()
        var row = 0
        repeat 4 {
            var col = 0
            repeat 9 {
                goto(-360 + col * 90, 180 - row * 36)
                set_color(240 - row * 30, 90 + row * 40, 120 + col * 12)
                clone()
                col += 1
            }
            row += 1
        }
    }

    when cloned {
        show()
        set_shape("rect")
        set_size(80, 26)
        forever {
            if touching("Ball") {
                score += 10
                broadcast "brick_hit"
                delete_clone()
            }
        }
    }
}
