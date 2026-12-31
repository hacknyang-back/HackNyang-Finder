use crate::{scan::*,query::Query};
use std::{path::PathBuf,fs};
pub fn sandbox()->PathBuf{
    let d=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lab");
    check_dirs(&d).unwrap();
    let root=d.join(format!("case-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();local(&root).unwrap()
}
pub fn collect(rs:&Roots)->(Rows,Report){
    let mut rows=vec![];let rep=scan(rs,&Control::default(),|b,_|rows.extend(b));(rows,rep)
}
#[test]fn s03_s04(){
    let p=sandbox();let a=p.join("강의");let b=p.join("강의2");fs::create_dir(&a).unwrap();fs::create_dir(&b).unwrap();
    let long=a.join("긴".repeat(150)).join("문자".repeat(65));fs::create_dir_all(&long).unwrap();
    let f=long.join("도커 😺.txt");fs::write(&f,"네트워크").unwrap();
    fs::write(b.join("비밀.txt"),"1").unwrap();
    let rs=vec![(p.clone(),Role::Target),(a.clone(),Role::Protect),(b,Role::Skip)];
    let c=Control::default();c.cancel();assert_eq!(scan(&rs,&c,|_,_|panic!()).count,0);
    let watch=Watch::start(&rs);
    let (rows,r)=collect(&rs);assert_eq!(r.count,1);assert_eq!(rows[0].role,Role::Protect);
    assert!(Query::parse("ㄷㅋ modified:30d").unwrap().matches(&rows[0]));
    assert_eq!(rows[0].plain("워크",&Control::default()),Ok(true));
    fs::rename(&f,a.join("변경.txt")).unwrap();
    assert!(watch.changed());assert!(rows[0].reader().is_err());
    assert_eq!(collect(&rs).0[0].name,"변경.txt");
    assert!(skip_attr(0x400000));assert!(skip_attr(0x400));assert!(skip_attr(0x1000));
    assert!(local(std::path::Path::new(r"\\host\path")).is_err());
}
