//! RGB 到 ANSI 256 色码转换
//!
//! ANSI 256 色表:
//! - 0-15: 标准色（不在本转换范围，因为映射不唯一）
//! - 16-231: 6x6x6 RGB 立方体
//! - 232-255: 24 级灰度

use syntect::highlighting::Color;

/// 6x6x6 RGB 立方体中每个通道的离散值
const CUBE_STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// 将 RGB 颜色值转换为最接近的 ANSI 256 色码
///
/// 算法:
/// 1. 计算 RGB 立方体（16-231）中的最近颜色及欧氏距离
/// 2. 计算灰度（232-255）中的最近颜色及欧氏距离
/// 3. 取距离更小的结果
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    // ── RGB 立方体候选 ──
    let cr = nearest_cube_index(r);
    let cg = nearest_cube_index(g);
    let cb = nearest_cube_index(b);
    let cube_color = 16 + 36 * cr + 6 * cg + cb;
    let cube_dist = color_distance(
        r,
        g,
        b,
        CUBE_STEPS[cr as usize],
        CUBE_STEPS[cg as usize],
        CUBE_STEPS[cb as usize],
    );

    // ── 灰度候选 ──
    // 灰度范围: 232-255 对应亮度 8, 18, 28, ..., 238
    let gray_avg = (r as u16 + g as u16 + b as u16) / 3;
    let gray_index = if gray_avg < 4 {
        0
    } else if gray_avg > 243 {
        23
    } else {
        ((gray_avg - 4) / 10) as u8
    };
    let gray_value = 8 + 10 * gray_index;
    let gray_code = 232 + gray_index;
    let gray_dist = color_distance(r, g, b, gray_value, gray_value, gray_value);

    if gray_dist < cube_dist {
        gray_code
    } else {
        cube_color
    }
}

/// 将 syntect Color 转换为 ANSI 256 色码
pub fn syntect_color_to_ansi256(color: Color) -> u8 {
    rgb_to_ansi256(color.r, color.g, color.b)
}

/// 找到 RGB 值在 6x6x6 立方体中最接近的索引（0-5）
fn nearest_cube_index(value: u8) -> u8 {
    for (i, &step) in CUBE_STEPS.iter().enumerate() {
        if value <= step {
            return i as u8;
        }
    }
    5
}

/// 计算两个 RGB 颜色的欧氏距离平方
fn color_distance(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8) -> u32 {
    let dr = r1 as i32 - r2 as i32;
    let dg = g1 as i32 - g2 as i32;
    let db = b1 as i32 - b2 as i32;
    (dr * dr + dg * dg + db * db) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pure_black() {
        // (0,0,0) 映射到立方体色码 16（所有索引都是 0）
        assert_eq!(rgb_to_ansi256(0, 0, 0), 16);
    }

    #[test]
    fn test_pure_white() {
        // (255,255,255) 映射到立方体色码 231（所有索引都是 5）
        assert_eq!(rgb_to_ansi256(255, 255, 255), 231);
    }

    #[test]
    fn test_pure_red() {
        // 纯红 (255,0,0) 应该映射到某个红色
        let code = rgb_to_ansi256(255, 0, 0);
        // 应该在 RGB 立方体内（16-231）
        assert!(code >= 16 && code <= 231);
        // 红色通道索引应该是 5（最大）
        let r_index = (code - 16) / 36;
        assert_eq!(r_index, 5);
    }

    #[test]
    fn test_mid_gray() {
        // 中灰色 (128,128,128) 应该映射到灰度区
        let code = rgb_to_ansi256(128, 128, 128);
        // 灰度范围是 232-255
        assert!(code >= 232);
    }

    #[test]
    fn test_syntect_color_conversion() {
        let color = Color {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        };
        let code = syntect_color_to_ansi256(color);
        // 应该与直接调用 rgb_to_ansi256 相同
        assert_eq!(code, rgb_to_ansi256(255, 0, 0));
    }

    #[test]
    fn test_near_gray_prefers_gray_ramp() {
        // 接近灰色的颜色应该优先选择灰度而非立方体
        // (130, 130, 130) 非常接近灰度 128
        let code = rgb_to_ansi256(130, 130, 130);
        assert!(code >= 232);
    }
}
