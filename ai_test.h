#pragma once
// The AI section, with a made-up password store and made-up servers.
static void aiTest(){
  check(Ai::goodAddress("https://ai.example.org/").toString()=="https://ai.example.org"&&Ai::goodAddress("http://localhost:8080").isValid(),"good addresses");
  for(const auto &bad:{"http://ai.example.org","https://me:x@ai.example.org","ai.example.org","https://","ftp://ai.example.org","https://ai.example.org/?a=b","javascript:alert(1)"})check(Ai::goodAddress(bad).isEmpty(),"an address that can't be used");
  Ai a;QHash<QString,QByteArray> safe;QList<QPair<QString,QByteArray>> out;int code=200;bool keeps=true;
  const auto fit=[&](Ai &x){x.store.put=[&](QString w,QByteArray s,std::function<void(bool)> d){if(keeps)safe[w]=s;d(keeps);};x.store.get=[&](QString w,std::function<void(QByteArray)> d){d(safe.value(w));};x.store.drop=[&](QString w,std::function<void(bool)> d){safe.remove(w);d(true);};
   x.ask=[&](const QUrl &u,const QByteArray &s,std::function<void(int)> d){out<<qMakePair(u.toString(),s);d(code);};};
  fit(a);
  check(a.use()=="none"&&!a.serverSaved()&&!a.routerSaved()&&a.address().isEmpty(),"nothing is preset");
  a.choose("router");a.choose("server");check(a.use()=="none","what is not saved can't be chosen");
  code=401;a.testAndSave("server","https://ai.example.org","made-up");check(!a.serverSaved()&&safe.isEmpty()&&!a.good()&&a.notice().contains("does not accept"),"a wrong one is not saved, and it says why");
  code=302;a.testAndSave("server","https://ai.example.org","made-up");check(!a.serverSaved()&&safe.isEmpty(),"an answer that leads elsewhere is not followed");
  code=200;keeps=false;a.testAndSave("server","https://ai.example.org","made-up");check(!a.serverSaved(),"without the password store, nothing is saved");keeps=true;
  a.testAndSave("server","https://ai.example.org/","made-up");check(a.serverSaved()&&a.good()&&a.address()=="https://ai.example.org"&&a.use()=="none"&&out.last().first=="https://ai.example.org/v1/models","saved, and still not used");
  a.choose("server");check(a.use()=="server","now it can be chosen");
  out.clear();a.testAndSave("server","https://other.example.org","");check(out.isEmpty(),"the saved one never goes to another address");
  a.testAndSave("server","https://ai.example.org","");check(out.size()==1&&out[0].second=="made-up"&&a.good(),"it can be tested again");
  out.clear();a.testAndSave("router","","made up\n x");check(out.isEmpty(),"something that is no key is not sent");
  a.testAndSave("router","","other-one");check(a.routerSaved()&&out.last().first=="https://openrouter.ai/api/v1/key"&&a.use()=="server","the second one does not take over");
  QSettings().sync();const auto file=fixture::read(QSettings().fileName());check(file.contains("ai.example.org")&&!file.contains("made-up")&&!file.contains("other-one"),"neither is in the settings file");
  Ai again;fit(again);check(again.use()=="server"&&again.serverSaved()&&again.routerSaved(),"remembered");
  again.remove("server");check(again.use()=="none"&&!again.serverSaved()&&again.address().isEmpty()&&!safe.contains("server")&&again.routerSaved(),"removing it turns AI off");
}
