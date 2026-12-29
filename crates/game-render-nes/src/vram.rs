//! VRAMStruct 记录的**纯解析**（无逻辑侧依赖，P1 乙批）。
//!
//! 语义锚（A 级）：`VRAMStructWriteData: ; 07:C2E4`（refs/m1disasm/SRC/prg7_engine.asm:813）
//! ——hi==0 ⇒ 结束；ctrl bit7 ⇒ PPU 增量 32（SetPPUInc 07:C318）；
//! ctrl bit6 ⇒ RLE；ctrl&0x3F=计数，0 ⇒ 256（dex/bne 环）。
//!
//! 本模块只产出「记录视图」，寄存器写入由 `legacy-core` 的消费端执行（行为零变）。

/// 一条 VRAMStruct 记录（借用原始 blob）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VramRecord<'a> {
    pub addr_hi: u8,
    pub addr_lo: u8,
    pub ctrl: u8,
    /// 是否为 RLE 记录（ctrl bit6）。
    pub repeat: bool,
    /// 写次数：ctrl&0x3F，0 ⇒ 256。
    pub count: usize,
    /// 数据字节：RLE 为 `[b; count]` 视图的原始单字节，非 RLE 为 `count` 字节。
    pub data: VramData<'a>,
}

/// 记录数据视图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VramData<'a> {
    /// RLE：单字节重复 `count` 次。
    Repeat(u8),
    /// 直写：`count` 字节。
    Bytes(&'a [u8]),
}

impl VramRecord<'_> {
    /// SetPPUInc：ctrl bit7 ⇒ 增量 32，否则 1。
    pub fn increment_down(&self) -> bool {
        self.ctrl & 0x80 != 0
    }

    /// 记录在 blob 中占用的字节数（hi/lo/ctrl + 1 或 count）。
    pub fn blob_len(&self) -> usize {
        3 + match self.data {
            VramData::Repeat(_) => 1,
            VramData::Bytes(b) => b.len(),
        }
    }
}

/// 逐记录解析；遇到 hi==0（VRAMStructEnd）即停止并返回该终止符位置。
///
/// 返回 `Some(end_index)`；blob 截断（缺 lo/ctrl/数据）时返回 `None`。
pub fn for_each_record<'a>(blob: &'a [u8], mut f: impl FnMut(VramRecord<'a>)) -> Option<usize> {
    let mut i = 0usize;
    loop {
        if i >= blob.len() {
            return None;
        }
        let hi = blob[i];
        if hi == 0 {
            return Some(i);
        }
        if i + 2 >= blob.len() {
            return None;
        }
        let lo = blob[i + 1];
        let ctrl = blob[i + 2];
        let count = match ctrl & 0x3F {
            0 => 256usize,
            n => n as usize,
        };
        let repeat = ctrl & 0x40 != 0;
        if repeat {
            if i + 3 >= blob.len() {
                return None;
            }
            f(VramRecord {
                addr_hi: hi,
                addr_lo: lo,
                ctrl,
                repeat,
                count,
                data: VramData::Repeat(blob[i + 3]),
            });
            i += 4;
        } else {
            if i + 3 + count > blob.len() {
                return None;
            }
            f(VramRecord {
                addr_hi: hi,
                addr_lo: lo,
                ctrl,
                repeat,
                count,
                data: VramData::Bytes(&blob[i + 3..i + 3 + count]),
            });
            i += 3 + count;
        }
    }
}

/// 名表基址：`HiPPUTable[nt]`（asm `$C19F` = 20/24/28/2C）。
pub fn name_table_base(nt: u8) -> u16 {
    0x2000 + 0x400 * (nt as u16 & 3)
}

/// 单名表清屏字节数：NT + 属性表 = 1024 B（`ClearNameTable 07:C175`）。
pub const NAME_TABLE_CLEAR_LEN: usize = 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_straight_and_rle_and_end() {
        // hi/lo/ctrl=0x02（2 字节直写）+ 两个数据；再一条 RLE ctrl=0x41；再终止 0
        let blob = [0x20u8, 0x00, 0x02, 0xAA, 0xBB, 0x3F, 0x00, 0x41, 0x7E, 0x00];
        let mut n = 0;
        let end = for_each_record(&blob, |r| {
            n += 1;
            if n == 1 {
                assert_eq!(r.count, 2);
                assert_eq!(r.data, VramData::Bytes(&[0xAA, 0xBB]));
                assert!(!r.increment_down());
            } else {
                assert_eq!(r.count, 1);
                assert_eq!(r.data, VramData::Repeat(0x7E));
            }
        });
        assert_eq!(n, 2);
        assert_eq!(end, Some(9));
    }

    #[test]
    fn zero_count_means_256_and_rejects_truncation() {
        let blob = [0x20u8, 0x00, 0x40, 0xFF]; // RLE count=0 ⇒ 256
        let mut seen = 0;
        let end = for_each_record(&blob, |r| {
            seen += 1;
            assert_eq!(r.count, 256);
        });
        assert_eq!(seen, 1);
        assert_eq!(end, None); // 缺终止符
        assert_eq!(for_each_record(&[0x20, 0x00], |_| {}), None);
    }
}
