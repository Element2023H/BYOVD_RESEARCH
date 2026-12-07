use std::collections::HashSet;
use std::hash::{Hash};
use std::mem::size_of;
use std::sync::LazyLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};


const fn utf16_len(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut len = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let char_len = if b < 0x80 {
            1
        } else if b < 0xE0 {
            2
        } else if b < 0xF0 {
            3
        } else {
            4
        };
        len += if char_len == 4 { 2 } else { 1 };
        i += char_len;
    }
    len
}

const fn encode_utf16_lower<const N: usize>(s: &str) -> [u16; N] {
    let bytes = s.as_bytes();
    let mut out = [0u16; N];
    let mut i = 0;
    let mut out_idx = 0;

    while i < bytes.len() {
        let b0 = bytes[i];
        if b0 < 0x80 {
            out[out_idx] = (b0 as u8).to_ascii_lowercase() as u16;
            out_idx += 1;
            i += 1;
        } else if b0 < 0xE0 {
            let cp = (((b0 & 0x1F) as u32) << 6) | ((bytes[i + 1] & 0x3F) as u32);
            out[out_idx] = cp as u16;
            out_idx += 1;
            i += 2;
        } else if b0 < 0xF0 {
            let cp = (((b0 & 0x0F) as u32) << 12)
                | (((bytes[i + 1] & 0x3F) as u32) << 6)
                | ((bytes[i + 2] & 0x3F) as u32);
            out[out_idx] = cp as u16;
            out_idx += 1;
            i += 3;
        } else {
            let cp = (((b0 & 0x07) as u32) << 18)
                | (((bytes[i + 1] & 0x3F) as u32) << 12)
                | (((bytes[i + 2] & 0x3F) as u32) << 6)
                | ((bytes[i + 3] & 0x3F) as u32);
            let sub = cp - 0x10000;
            out[out_idx] = ((sub >> 10) + 0xD800) as u16;
            out[out_idx + 1] = ((sub & 0x3FF) + 0xDC00) as u16;
            out_idx += 2;
            i += 4;
        }
    }
    out
}

macro_rules! wide {
    ($s:expr) => {{
        const LEN: usize = utf16_len($s);
        const BUF: [u16; LEN] = encode_utf16_lower::<LEN>($s);
        WideIgnoreCase::new(&BUF)
    }};
}


#[repr(transparent)]
#[derive(Debug, Eq, PartialEq, Hash)]
pub struct WideIgnoreCase(pub [u16]);

impl WideIgnoreCase {
    #[inline]
    pub const fn new(slice: &[u16]) -> &Self {
        // SAFETY: #[repr(transparent)]
        unsafe { &*(slice as *const [u16] as *const Self) }
    }

    #[inline]
    #[allow(dead_code)]
    pub fn from_nul_terminated(buf: &[u16]) -> &Self {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Self::new(&buf[..len])
    }
}

#[inline]
fn to_lower_wide(src: &[u16], dst: &mut [u16]) -> usize {
    let len = src.len().min(dst.len());
    for i in 0..len {
        let c = src[i];
        dst[i] = if c <= 0x7F {
            (c as u8).to_ascii_lowercase() as u16
        } else {
            c
        };
    }
    len
}

static RAW_NAMES: &[&WideIgnoreCase] = &[
    // Acronis
    wide!("acronis_agent.exe"),
    wide!("backupandrecoveryagent.exe"),
    wide!("managementagenthost.exe"),
    wide!("mms.exe"),

    // AlienVault
    wide!("alienvault-agent.exe"),
    wide!("osqueryd.exe"),

    // Avast
    wide!("afwserv.exe"),
    wide!("aswengsrv.exe"),
    wide!("aswidsagent.exe"),
    wide!("aswtoolssvc.exe"),
    wide!("avastsvc.exe"),
    wide!("avastui.exe"),
    wide!("bccavsvc.exe"),
    wide!("wsc_proxy.exe"),

    // AVG
    wide!("avgui.exe"),
    wide!("avgsvc.exe"),
    wide!("avgnt.exe"),
    wide!("avgsvca.exe"),
    wide!("avgtoolssvc.exe"),

    // Binary Defense
    wide!("binarydefenseagent.exe"),

    // Bitdefender
    wide!("arrakis3.exe"),
    wide!("bdavscanner.exe"),
    wide!("bdfstray.exe"),
    wide!("bdfileserver.exe"),
    wide!("bdlived2.exe"),
    wide!("bdlogger.exe"),
    wide!("bdscheduler.exe"),
    wide!("bdstatistics.exe"),
    wide!("bdagent.exe"),
    wide!("bdemsrv.exe"),
    wide!("bdntwrk.exe"),
    wide!("bdredline.exe"),
    wide!("bdregsvr2.exe"),
    wide!("bdservicehost.exe"),

    // Blumira
    wide!("blumiraagent.exe"),

    // Bromium
    wide!("bromiumdaemon.exe"),
    wide!("brdifxapi.exe"),

    // Carbon Black
    wide!("cb.exe"),
    wide!("cbcomms.exe"),
    wide!("cbdefense.exe"),
    wide!("carbonsensor.exe"),
    wide!("repmgr.exe"),

    // Cisco Talos
    wide!("cfrutil.exe"),
    wide!("ciscoampcefwdriver.exe"),
    wide!("cisco_amp_connector.exe"),
    wide!("immunet.exe"),

    // CrowdStrike
    wide!("arwsrvc.exe"),
    wide!("arcupdate.exe"),
    wide!("csfalconcontainer.exe"),
    wide!("csfalconservice.exe"),
    wide!("csfalconui.exe"),
    wide!("csfalcondataprotect.exe"),
    wide!("csfalcondaterepair.exe"),
    wide!("reprsvc.exe"),

    // Cynet
    wide!("cyneteps.exe"),
    wide!("cynetms.exe"),
    wide!("cynetsvc.exe"),

    // Cybereason
    wide!("activeconsole.exe"),
    wide!("cybereason.exe"),
    wide!("cybereasonactiveprobe.exe"),
    wide!("cybereasoncr.exe"),

    // Cyvera
    wide!("cyveraconsole.exe"),
    wide!("cyveraservice.exe"),
    wide!("cyvragentsvc.exe"),
    wide!("cyvrfsflt.exe"),

    // Cylance / BlackBerry
    wide!("cylancesvc.exe"),

    // Darktrace
    wide!("darktracetsa.exe"),

    // Deep Instinct
    wide!("deepinstinct.exe"),
    wide!("deepinstinctservice.exe"),
    wide!("diagentservice.exe"),

    // Elastic
    wide!("a2guard.exe"),
    wide!("a2service.exe"),

    // ESET
    wide!("eamonm.exe"),
    wide!("eamsi.exe"),
    wide!("ecls.exe"),
    wide!("efwd.exe"),
    wide!("egui.exe"),
    wide!("eguiproxy.exe"),
    wide!("ekrn.exe"),
    wide!("ekrnepfw.exe"),
    wide!("eraagent.exe"),
    wide!("eraagentsvc.exe"),

    // Fortinet
    wide!("firesvc.exe"),
    wide!("firetray.exe"),
    wide!("fortitray.exe"),
    wide!("fortiedr.exe"),
    wide!("fw.exe"),

    // G DATA
    wide!("gddserver.exe"),
    wide!("qhpisvr.exe"),
    wide!("quhlpsvc.exe"),
    wide!("sapissvc.exe"),

    // Heimdal
    wide!("heimdalsecurityagent.exe"),

    // Huntress
    wide!("huntressagent.exe"),
    wide!("huntressrmm.exe"),

    // Kaspersky
    wide!("avp.exe"),
    wide!("avpsus.exe"),
    wide!("avpui.exe"),
    wide!("kavfs.exe"),
    wide!("kavfsscs.exe"),
    wide!("kavfswh.exe"),
    wide!("kavfswp.exe"),
    wide!("kavtray.exe"),
    wide!("klactprx.exe"),
    wide!("klcsldcl.exe"),
    wide!("klcsweb.exe"),
    wide!("klnagent.exe"),
    wide!("klnagchk.exe"),
    wide!("klscctl.exe"),
    wide!("klserver.exe"),
    wide!("klwtblfs.exe"),
    wide!("kpf4ss.exe"),
    wide!("ksde.exe"),
    wide!("ksdeui.exe"),
    wide!("vapm.exe"),

    // LogRhythm
    wide!("logprocessorservice.exe"),

    // McAfee / Trellix
    wide!("agmservice.exe"),
    wide!("agsservice.exe"),
    wide!("masvc.exe"),
    wide!("macmnsvc.exe"),
    wide!("mcafeeagent.exe"),
    wide!("mcshield.exe"),
    wide!("mfeann.exe"),
    wide!("mfevtps.exe"),
    wide!("mfetp.exe"),
    wide!("mfeepehost.exe"),
    wide!("mfefire.exe"),
    wide!("mfemactl.exe"),
    wide!("mfemacsvc.exe"),
    wide!("mfemgr.exe"),
    wide!("mfemms.exe"),
    wide!("mgntsvc.exe"),
    wide!("modulecoreservice.exe"),
    wide!("tepfsvc.exe"),

    // Microsoft Defender
    wide!("msascui.exe"),
    wide!("msascuil.exe"),
    wide!("mpdefendercoreservice.exe"),
    wide!("msmpeng.exe"),
    wide!("msmpsvc.exe"),
    wide!("mssense.exe"),
    wide!("msseces.exe"),
    wide!("nissrv.exe"),
    wide!("securityhealthservice.exe"),
    wide!("securityhealthsystray.exe"),
    wide!("sensecncproxy.exe"),
    wide!("senseir.exe"),
    wide!("sensendr.exe"),
    wide!("sensesampleuploader.exe"),
    wide!("smartscreen.exe"),
    wide!("windefend.exe"),

    // Morphisec
    wide!("morphisecservice.exe"),

    // Norton / Symantec
    wide!("ccapp.exe"),
    wide!("ccsvchst.exe"),
    wide!("ns.exe"),
    wide!("nsservice.exe"),
    wide!("nortonsecurity.exe"),
    wide!("rtvscan.exe"),
    wide!("sepmasterservice.exe"),
    wide!("sepwscsvc64.exe"),
    wide!("smc.exe"),
    wide!("smcgui.exe"),
    wide!("snac.exe"),
    wide!("symcorpui.exe"),
    wide!("symwsc.exe"),

    // OSSEC / Wazuh
    wide!("ossec-agent.exe"),
    wide!("wazuh-agent.exe"),

    // Palo Alto Networks
    wide!("cortexservice.exe"),
    wide!("trapsagent.exe"),
    wide!("trapsd.exe"),
    wide!("traps.exe"),

    // Panda Security
    wide!("panda_url_filtering.exe"),
    wide!("pavfnsvr.exe"),
    wide!("pavsrv.exe"),
    wide!("psanhost.exe"),
    wide!("pselamsvc.exe"),
    wide!("psuamain.exe"),
    wide!("psuaservice.exe"),
    wide!("pangps.exe"),

    // Qualys
    wide!("qualys-cloud-agent.exe"),
    wide!("qualysagent.exe"),

    // Rapid7
    wide!("ir_agent.exe"),
    wide!("rapid7_endpoint.exe"),

    // Red Canary
    wide!("redcanaryagent.exe"),

    // Sangfor
    wide!("csaagent.exe"),
    wide!("csaservice.exe"),
    wide!("sangforagent.exe"),
    wide!("sangforcsa.exe"),
    wide!("sangforedr.exe"),
    wide!("sangforinterface.exe"),
    wide!("sangformonitor.exe"),
    wide!("sangforprotect.exe"),
    wide!("sangforservice.exe"),
    wide!("sangfortray.exe"),
    wide!("sangforud.exe"),

    // SentinelOne
    wide!("sentinel.exe"),
    wide!("sentinelagent.exe"),
    wide!("sentinelagentworker.exe"),
    wide!("sentinelctl.exe"),
    wide!("sentinelhelperservice.exe"),
    wide!("sentinelmemoryscanner.exe"),
    wide!("sentinelpowershellextension.exe"),
    wide!("sentinelranger.exe"),
    wide!("sentinelservicehost.exe"),
    wide!("sentinelstaticengine.exe"),
    wide!("sentinelstaticenginescanner.exe"),
    wide!("sentinelui.exe"),

    // SonicWall
    wide!("sonicwallclientprotectionservice.exe"),
    wide!("swc_service.exe"),

    // Sophos
    wide!("hmpalert.exe"),
    wide!("mcsagent.exe"),
    wide!("mcsclient.exe"),
    wide!("savapi.exe"),
    wide!("savadminservice.exe"),
    wide!("savservice.exe"),
    wide!("sedservice.exe"),
    wide!("sophosadsyncservice.exe"),
    wide!("sophosclean.exe"),
    wide!("sophoscleanm64.exe"),
    wide!("sophosfimservice.exe"),
    wide!("sophosfs.exe"),
    wide!("sophoshealth.exe"),
    wide!("sophoslivequeryservice.exe"),
    wide!("sophosmtr.exe"),
    wide!("sophosmtrextension.exe"),
    wide!("sophosnetfilter.exe"),
    wide!("sophosntpservice.exe"),
    wide!("sophososquery.exe"),
    wide!("sophososqueryextension.exe"),
    wide!("sophos.policyevaluation.service.exe"),
    wide!("sophossafestore64.exe"),
    wide!("sophosui.exe"),
    wide!("sophosupdatemgr.exe"),
    wide!("sophosav.exe"),
    wide!("sophossps.exe"),
    wide!("sspservice.exe"),

    // Tanium
    wide!("taniumclient.exe"),
    wide!("taniumcx.exe"),
    wide!("tanclient.exe"),

    // ThreatLocker
    wide!("threatlockerconsent.exe"),
    wide!("threatlockerservice.exe"),
    wide!("threatlockertray.exe"),

    // Trend Micro
    wide!("coreframeworkhost.exe"),
    wide!("coreserviceshell.exe"),
    wide!("ntrtscan.exe"),
    wide!("ofcservice.exe"),
    wide!("ofcddasvr.exe"),
    wide!("pccntmon.exe"),
    wide!("pccnt.exe"),
    wide!("tisafe.exe"),
    wide!("tisafesvc.exe"),
    wide!("tmccsf.exe"),
    wide!("tmicagentsetting.exe"),
    wide!("tmbmsrv.exe"),
    wide!("tm_netsrv.exe"),
    wide!("tmlisten.exe"),
    wide!("tmntsrv.exe"),
    wide!("tmpfw.exe"),
    wide!("tmproxy.exe"),
    wide!("tmprefilter.exe"),
    wide!("tmssclient.exe"),
    wide!("tmsainstance64.exe"),
    wide!("tmwscsvc.exe"),
    wide!("voneagentconsole.exe"),
    wide!("voneagentconsoletray.exe"),

    // Uptycs
    wide!("vectoragent.exe"),
    wide!("uptycsagent.exe"),

    // Varonis
    wide!("datadvantage.exe"),
    wide!("varonisagent.exe"),

    // WatchGuard
    wide!("wlcsservice.exe"),

    // Webroot
    wide!("wrsa.exe"),
    wide!("wrskyclient.exe"),
    wide!("wrsvc.exe"),

    // Windows Sysinternals
    wide!("sysmon.exe"),
    wide!("sysmon64.exe"),

    // Zscaler
    wide!("zlclient.exe"),

    // 360
    wide!("zhudongfangyu.exe"),
];


pub static WIDE_NAME_SET: LazyLock<HashSet<&'static WideIgnoreCase>> =
    LazyLock::new(|| RAW_NAMES.iter().copied().collect());


#[inline]
#[allow(dead_code)]
pub fn contains_wide_nul(sz_exe_file: &[u16]) -> bool {
    let mut lower = [0u16; 260];
    let src = WideIgnoreCase::from_nul_terminated(sz_exe_file);
    let len = to_lower_wide(&src.0, &mut lower);
    WIDE_NAME_SET.contains(WideIgnoreCase::new(&lower[..len]))
}

#[inline]
pub fn contains_wide_slice(name: &[u16]) -> bool {
    let mut lower = [0u16; 260];
    let len = to_lower_wide(name, &mut lower);
    WIDE_NAME_SET.contains(WideIgnoreCase::new(&lower[..len]))
}

pub struct ProcessSnapshot {
    handle: HANDLE,
    entry: PROCESSENTRY32W,
    first: bool,
}

impl ProcessSnapshot {
    pub fn new() -> windows::core::Result<Self> {
        let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

        Ok(Self {
            handle,
            entry,
            first: true,
        })
    }
}

impl Drop for ProcessSnapshot {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            let _ = unsafe { CloseHandle(self.handle) };
        }
    }
}

pub struct ProcessInfo {
    pub pid: u32,
    pub name: Vec<u16>,
}

impl Iterator for ProcessSnapshot {
    type Item = ProcessInfo;

    fn next(&mut self) -> Option<Self::Item> {
        let ok = if self.first {
            self.first = false;
            unsafe { Process32FirstW(self.handle, &mut self.entry).is_ok() }
        } else {
            unsafe { Process32NextW(self.handle, &mut self.entry).is_ok() }
        };

        if !ok {
            return None;
        }

        let len = self
            .entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(self.entry.szExeFile.len());

        Some(ProcessInfo {
            pid: self.entry.th32ProcessID,
            name: self.entry.szExeFile[..len].to_vec(),
        })
    }
}

pub fn find_matching_processes() -> windows::core::Result<Vec<(u32, String)>> {
    let snapshot = ProcessSnapshot::new()?;

    let matched = snapshot
        .filter(|p| contains_wide_slice(&p.name))
        .map(|p| {
            let name = String::from_utf16_lossy(&p.name);
            (p.pid, name)
        })
        .collect();

    Ok(matched)
}
#[allow(dead_code)]
pub fn find_matching_pids() -> windows::core::Result<Vec<u32>> {
    let snapshot = ProcessSnapshot::new()?;

    let matched = snapshot
        .filter(|p| contains_wide_slice(&p.name))
        .map(|p| p.pid)
        .collect();

    Ok(matched)
}
