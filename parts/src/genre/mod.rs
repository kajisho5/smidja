//! ジャンルごとの部品。番号は docs/parts.md と同じ

use crate::base::part::Entry;

macro_rules! genres {
    ($($name:ident $id:literal)*) => {
        $(pub mod $name;)*
        /// (番号の頭, 部品)
        pub const ALL: &[(&str, &[Entry])] = &[$(($id, $name::ALL)),*];
    };
}
genres! {
    fd "FD"
    ct "CT"
    tp "TP"
    tl "TL"
    cl "CL"
    tr "TR"
    au "AU"
    mx "MX"
    mt "MT"
    mi "MI"
    ae "AE"
    se "SE"
    dv "DV"
    br "BR"
    pj "PJ"
    ly "LY"
    co "CO"
    ic "IC"
    rc "RC"
    ls "LS"
    ms "MS"
    sp "SP"
    vd "VD"
    cb "CB"
}
