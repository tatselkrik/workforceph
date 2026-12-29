//! Explicitly parked new drafts. Never copies a pending action, token or response.
use super::*;
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io, path::PathBuf};

#[cfg(windows)]
use std::io::{Read, Write};

#[cfg(windows)]
fn protected(input: &[u8], scope: &[u8; 32], seal: bool) -> io::Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let blob = |slice: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: slice.len() as u32,
        pbData: slice.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // The input buffers live for the call. Both APIs allocate their output with LocalAlloc.
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &blob(input),
                null(),
                &blob(scope),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob(input),
                null_mut(),
                &blob(scope),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(io::Error::last_os_error());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}

type Key = [u8; 32];
#[derive(Clone, Copy)]
pub(super) enum Slot {
    Interview(Uuid),
    Task(Uuid),
    Service,
}
impl Slot {
    fn key(self, data: &Snapshot) -> Option<Key> {
        if !search_index::available(data)
            || data.company.id.is_nil()
            || (data.mode != Mode::Demo && data.access.user_id.is_nil())
        {
            return None;
        }
        let hiring = || {
            workspaces::visible(Page::Hiring, data)
                && crate::hiring::authorize(&data.access, data).is_ok()
        };
        let (kind, id) = match self {
            Self::Interview(id)
                if hiring() && crate::hiring::record(data, id).is_ok_and(|a| !a.archived) =>
            {
                ("interview", id)
            }
            Self::Task(id)
                if hiring()
                    && data.onboarding.cases.iter().any(|c| {
                        c.company_id == data.company.id && c.id == id && c.status == "open"
                    }) =>
            {
                ("task", id)
            }
            Self::Service
                if workspaces::visible(Page::Services, data)
                    && crate::services::admitted(
                        &data.access,
                        crate::services::Audience::Staff,
                    ) =>
            {
                ("service", data.access.employee_id?)
            }
            _ => return None,
        };
        Some(
            Sha256::new()
                .chain_update(b"workforce-hr-draft-v1")
                .chain_update(kind)
                .chain_update(data.company.id.as_bytes())
                .chain_update(data.access.user_id.as_bytes())
                .chain_update(data.access.employee_id.unwrap_or_default().as_bytes())
                .chain_update([u8::from(data.mode == Mode::Demo)])
                .chain_update(id.as_bytes())
                .finalize()
                .into(),
        )
    }
}

const MAX: u64 = 131072;
#[derive(Default)]
pub(super) struct Shelf {
    session: HashMap<Key, Vec<u8>>,
    notice: Option<(Key, &'static str)>,
    confirm: Option<Key>,
}
fn path(data: &Snapshot, key: &Key) -> Option<PathBuf> {
    if data.mode != Mode::Supabase || !cfg!(windows) {
        return None;
    }
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    root.is_absolute().then(|| {
        root.join("HRIS Desktop")
            .join("drafts")
            .join(format!("{:x}.bin", Sha256::digest(key)))
    })
}
impl Shelf {
    #[cfg(feature = "qa-screenshot")]
    pub(super) fn preview_request(&mut self, data: &Snapshot, draft: &impl Serialize) {
        if data.mode == Mode::Demo
            && let Some(key) = Slot::Service.key(data)
        {
            self.put(data, key, draft).unwrap();
        }
    }

    fn exists(&self, data: &Snapshot, key: &Key) -> bool {
        path(data, key).map_or_else(
            || self.session.contains_key(key),
            |p| p.try_exists().unwrap_or(true),
        )
    }
    fn put<T: Serialize>(&mut self, data: &Snapshot, key: Key, draft: &T) -> io::Result<()> {
        if self.exists(data, &key) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let bytes = serde_json::to_vec(draft)?;
        if bytes.len() as u64 > MAX / 2 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(windows)]
        if let Some(file) = path(data, &key) {
            let bytes = protected(&bytes, &key, true)?;
            fs::create_dir_all(file.parent().unwrap())?;
            let mut writer = fs::File::create_new(&file)?;
            let result = writer.write_all(&bytes).and_then(|_| writer.sync_all());
            drop(writer);
            if result.is_err() {
                let _ = fs::remove_file(&file);
            }
            return result;
        }
        self.session.insert(key, bytes);
        Ok(())
    }
    fn take<T: DeserializeOwned>(
        &mut self,
        data: &Snapshot,
        key: Key,
        valid: impl FnOnce(&T) -> bool,
    ) -> io::Result<T> {
        #[cfg(windows)]
        let bytes = if let Some(file) = path(data, &key) {
            let mut b = vec![];
            fs::File::open(file)?.take(MAX + 1).read_to_end(&mut b)?;
            if b.len() as u64 > MAX {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Some(protected(&b, &key, false)?)
        } else {
            None
        };
        #[cfg(not(windows))]
        let bytes: Option<Vec<u8>> = None;
        let bytes = bytes
            .as_ref()
            .or_else(|| self.session.get(&key))
            .ok_or(io::ErrorKind::NotFound)?;
        let item = serde_json::from_slice(bytes)?;
        if !valid(&item) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.remove(data, key)?;
        Ok(item)
    }
    fn remove(&mut self, data: &Snapshot, key: Key) -> io::Result<()> {
        if let Some(file) = path(data, &key) {
            fs::remove_file(file)?;
        } else {
            self.session.remove(&key);
        }
        self.confirm = None;
        self.notice = None;
        Ok(())
    }
    pub(super) fn park<T: Serialize>(
        &mut self,
        ui: &mut Ui,
        data: &Snapshot,
        slot: Slot,
        draft: &T,
    ) -> bool {
        let Some(key) = slot.key(data) else {
            return false;
        };
        let occupied = self.exists(data, &key);
        let local = path(data, &key).is_some();
        let save = ui
            .add_enabled(
                !occupied,
                egui::Button::new(if local {
                    "Save for later"
                } else {
                    "Keep this session"
                }),
            )
            .on_disabled_hover_text("An earlier draft is saved here. Resume or delete it first.")
            .on_hover_text(if local {
                "Keep an encrypted copy on this Windows PC and close the form."
            } else {
                "Keep this draft until you sign out or exit."
            });
        if save.clicked() {
            if self.put(data, key, draft).is_ok() {
                self.notice = None;
                self.confirm = None;
                return true;
            }
            self.notice = Some((key, "Could not keep this draft. Your edits are still open."));
        }
        self.message(ui, key);
        false
    }
    fn message(&self, ui: &mut Ui, key: Key) {
        if let Some((owner, msg)) = self.notice
            && key == owner
        {
            ui.colored_label(ui.visuals().warn_fg_color, msg);
        }
    }
    pub(super) fn resume<T: DeserializeOwned>(
        &mut self,
        ui: &mut Ui,
        data: &Snapshot,
        slot: Slot,
        valid: impl FnOnce(&T) -> bool,
    ) -> Option<T> {
        let key = slot.key(data)?;
        if !self.exists(data, &key) {
            return None;
        }
        let mut result = None;
        ui.push_id(key,|ui|{
            ui.horizontal_wrapped(|ui|{
                if self.confirm==Some(key){
                    ui.label("Delete the saved draft?");
                    if ui.button("Delete").clicked() && self.remove(data,key).is_err(){
                        self.notice=Some((key,"Could not remove this draft."));
                    }
                    if ui.button("Cancel").clicked(){self.confirm=None;}
                }else{
                    if ui.button("Resume draft").on_hover_text("Move the saved copy into the form. Save for later again before leaving.").clicked(){
                        match self.take(data,key,valid){
                            Ok(t)=>result=Some(t),
                            Err(_)=>self.notice=Some((key,"Unable to restore. Check current access, assignments and saved records.")),
                        }
                    }
                    if ui.link("Delete draft").clicked(){self.confirm=Some(key);}
                }
                self.message(ui,key);
            });
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_overwrite_rejected_restore_preserves_copy_and_resume_consumes_once() {
        let d = DemoStore::new().data;
        let mut shelf = Shelf::default();
        let key = [5; 32];
        shelf.put(&d, key, &"original").unwrap();
        assert!(shelf.put(&d, key, &"another").is_err());
        assert!(shelf.take::<String>(&d, key, |_| false).is_err());
        assert_eq!(shelf.take::<String>(&d, key, |_| true).unwrap(), "original");
        assert!(shelf.take::<String>(&d, key, |_| true).is_err());
        assert!(shelf.put(&d, key, &"x".repeat(MAX as usize)).is_err());
    }
    #[test]
    fn scope_changes_isolate_drafts_and_revoke_access() {
        let mut data = DemoStore::new().data;
        data.access.user_id = Uuid::new_v4();
        let key = Slot::Service.key(&data).unwrap();
        data.access.user_id = Uuid::new_v4();
        assert_ne!(Some(key), Slot::Service.key(&data));
        assert!(Slot::Interview(Uuid::new_v4()).key(&data).is_none());
        assert!(Slot::Task(Uuid::new_v4()).key(&data).is_none());
        data.mode = Mode::SignedOut;
        assert!(Slot::Service.key(&data).is_none());
    }
    #[cfg(windows)]
    #[test]
    fn windows_protection_binds_to_the_target() {
        let original = b"fictional draft";
        let sealed = protected(original, &[1; 32], true).unwrap();
        assert!(!sealed.windows(original.len()).any(|w| w == original));
        assert_eq!(protected(&sealed, &[1; 32], false).unwrap(), original);
        assert!(protected(&sealed, &[2; 32], false).is_err());
    }
}
