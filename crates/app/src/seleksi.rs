//! Seleksi banyak baris ala Explorer: klik = pilih satu, Ctrl+klik = tambah/lepas,
//! Shift+klik = rentang dari jangkar, Ctrl+Shift+klik = tambahkan rentang.
//!
//! Disimpan sebagai himpunan ID butir (bukan indeks baris), jadi seleksi tetap
//! benar sesudah daftar diurutkan atau ada baris yang dihapus.

use std::collections::HashSet;

#[derive(Debug, Default, Clone)]
pub struct Seleksi {
    id: HashSet<u64>,
    /// Titik awal rentang Shift: baris terakhir yang diklik tanpa Shift.
    jangkar: Option<u64>,
}

impl Seleksi {
    /// Klik pada baris `i` dari daftar ID berurutan `urutan`.
    pub fn klik(&mut self, urutan: &[u64], i: usize, ctrl: bool, shift: bool) {
        let Some(&id) = urutan.get(i) else { return };
        if shift {
            let awal = self.jangkar.and_then(|j| urutan.iter().position(|&x| x == j)).unwrap_or(i);
            let (a, b) = if awal <= i { (awal, i) } else { (i, awal) };
            if !ctrl {
                self.id.clear();
            }
            self.id.extend(&urutan[a..=b]);
            if self.jangkar.is_none() {
                self.jangkar = Some(id);
            }
        } else if ctrl {
            if !self.id.remove(&id) {
                self.id.insert(id);
            }
            self.jangkar = Some(id);
        } else {
            self.pilih_satu(id);
        }
    }

    pub fn pilih_satu(&mut self, id: u64) {
        self.id.clear();
        self.id.insert(id);
        self.jangkar = Some(id);
    }

    pub fn pilih_semua(&mut self, urutan: &[u64]) {
        self.id = urutan.iter().copied().collect();
        if self.jangkar.is_none_or(|j| !self.id.contains(&j)) {
            self.jangkar = urutan.first().copied();
        }
    }

    pub fn kosongkan(&mut self) {
        self.id.clear();
        self.jangkar = None;
    }

    #[cfg(test)]
    pub fn berisi(&self, id: u64) -> bool {
        self.id.contains(&id)
    }

    pub fn jumlah(&self) -> usize {
        self.id.len()
    }

    /// Buang ID yang sudah tidak ada di daftar.
    pub fn rapikan(&mut self, urutan: &[u64]) {
        let ada: HashSet<u64> = urutan.iter().copied().collect();
        self.id.retain(|id| ada.contains(id));
        if self.jangkar.is_some_and(|j| !ada.contains(&j)) {
            self.jangkar = None;
        }
    }

    /// Indeks baris terpilih menurut `urutan`, naik.
    pub fn indeks(&self, urutan: &[u64]) -> Vec<usize> {
        urutan.iter().enumerate().filter(|(_, id)| self.id.contains(id)).map(|(i, _)| i).collect()
    }

    /// Penanda per baris untuk model tampilan.
    pub fn penanda(&self, urutan: &[u64]) -> Vec<bool> {
        urutan.iter().map(|id| self.id.contains(id)).collect()
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    const U: [u64; 6] = [10, 11, 12, 13, 14, 15];

    #[test]
    fn klik_biasa_memilih_satu() {
        let mut s = Seleksi::default();
        s.klik(&U, 1, false, false);
        s.klik(&U, 3, false, false);
        assert_eq!(s.indeks(&U), vec![3]);
    }

    #[test]
    fn ctrl_klik_menambah_dan_melepas() {
        let mut s = Seleksi::default();
        s.klik(&U, 1, false, false);
        s.klik(&U, 3, true, false);
        s.klik(&U, 4, true, false);
        assert_eq!(s.indeks(&U), vec![1, 3, 4]);
        s.klik(&U, 3, true, false);
        assert_eq!(s.indeks(&U), vec![1, 4]);
    }

    #[test]
    fn shift_klik_rentang_dari_jangkar_dua_arah() {
        let mut s = Seleksi::default();
        s.klik(&U, 2, false, false);
        s.klik(&U, 5, false, true);
        assert_eq!(s.indeks(&U), vec![2, 3, 4, 5]);
        // Shift lagi dari jangkar yang sama, ke arah atas: rentang diganti.
        s.klik(&U, 0, false, true);
        assert_eq!(s.indeks(&U), vec![0, 1, 2]);
    }

    #[test]
    fn ctrl_shift_menambah_rentang() {
        let mut s = Seleksi::default();
        s.klik(&U, 0, false, false);
        s.klik(&U, 3, true, false); // jangkar pindah ke 3
        s.klik(&U, 5, true, true);
        assert_eq!(s.indeks(&U), vec![0, 3, 4, 5]);
    }

    #[test]
    fn shift_tanpa_jangkar_memilih_baris_itu() {
        let mut s = Seleksi::default();
        s.klik(&U, 4, false, true);
        assert_eq!(s.indeks(&U), vec![4]);
    }

    #[test]
    fn seleksi_ikut_id_sesudah_urut_ulang() {
        let mut s = Seleksi::default();
        s.klik(&U, 1, false, false);
        s.klik(&U, 2, true, false);
        let diurutkan = [15, 14, 13, 12, 11, 10];
        assert_eq!(s.indeks(&diurutkan), vec![3, 4]);
        assert_eq!(s.penanda(&diurutkan), vec![false, false, false, true, true, false]);
    }

    #[test]
    fn pilih_semua_rapikan_dan_kosongkan() {
        let mut s = Seleksi::default();
        s.pilih_semua(&U);
        assert_eq!(s.jumlah(), 6);
        s.rapikan(&[10, 12]);
        assert_eq!(s.jumlah(), 2);
        assert!(s.berisi(12) && !s.berisi(11));
        s.kosongkan();
        assert_eq!(s.jumlah(), 0);
        // Indeks di luar daftar diabaikan.
        s.klik(&U, 99, false, false);
        assert_eq!(s.jumlah(), 0);
    }
}
