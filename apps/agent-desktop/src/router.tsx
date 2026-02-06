import { NavLink, Route, Routes } from "react-router-dom";
import { HomePage } from "./views/home";
import { ModelSetupPage } from "./views/model-setup";
import { LogsPage } from "./views/logs";
import { LogDrawer } from "./components/log-drawer";

export function AppRouter() {
  return (
    <div className="app-shell">
      <aside>
        <h1>Agent Desktop</h1>
        <nav>
          <NavLink to="/">Home</NavLink>
          <NavLink to="/model-setup">Model Setup</NavLink>
          <NavLink to="/logs">Logs</NavLink>
        </nav>
      </aside>
      <main>
        <Routes>
          <Route path="/" element={<HomePage />} />
          <Route path="/model-setup" element={<ModelSetupPage />} />
          <Route path="/logs" element={<LogsPage />} />
        </Routes>
      </main>
      <LogDrawer />
    </div>
  );
}
