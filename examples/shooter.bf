// 2D 太空射擊範例（方向鍵或 WASD 移動，Space 發射雷射）
global score = 0
global hp = 5
global ship_x = 0
global ship_y = -200

sprite Ship {
    var speed = 360

    when start {
        set_background(10, 14, 24)
        set_shape("rect")
        set_size(46, 30)
        set_color(70, 205, 255)
        goto(0, -200)
    }

    when tick {
        var dx = 0
        var dy = 0
        if key_down("left") or key_down("a") { dx -= 1 }
        if key_down("right") or key_down("d") { dx += 1 }
        if key_down("up") or key_down("w") { dy += 1 }
        if key_down("down") or key_down("s") { dy -= 1 }
        ship_x = clamp(x() + dx * speed * dt(), -440, 440)
        ship_y = clamp(y() + dy * speed * dt(), -240, 180)
        goto(ship_x, ship_y)
        set_text("HP " + hp + "  SCORE " + score)
    }

    when key "space" {
        broadcast "fire"
    }
}

sprite Bullet {
    when start {
        hide()
    }

    when message "fire" {
        if not is_clone() {
            clone()
        }
    }

    when cloned {
        show()
        set_shape("rect")
        set_size(8, 22)
        set_color(255, 235, 110)
        goto(ship_x, ship_y + 22)
        set_velocity(0, 620)
        play_sound("laser")
        forever {
            if y() > 280 or touching("Meteor") {
                delete_clone()
            }
        }
    }
}

sprite Meteor {
    when start {
        hide()
        forever {
            wait 0.55
            clone()
        }
    }

    when cloned {
        show()
        set_shape("circle")
        var sz = random(28, 48)
        set_size(sz, sz)
        set_color(235, 105, 95)
        goto(random(-420, 420), 270)
        set_velocity(random(-55, 55), random(-170, -110))
        forever {
            if touching("Bullet") {
                score += 20
                play_sound("coin")
                delete_clone()
            }
            if touching("Ship") {
                hp -= 1
                play_sound("explode")
                print("被隕石擊中！剩餘 HP: " + hp)
                delete_clone()
            }
            if y() < -290 {
                delete_clone()
            }
        }
    }
}
