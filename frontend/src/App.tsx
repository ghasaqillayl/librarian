import { BrowserRouter, Route, Routes } from 'react-router-dom';
import RequireAuth from './components/RequireAuth';
import { AuthProvider } from './context/AuthContext';
import AppLayout from './layout/AppLayout';
import AuthLayout from './layout/AuthLayout';
import AddBookPage from './pages/AddBookPage';
import AdminPage from './pages/AdminPage';
import AnalyticsPage from './pages/AnalyticsPage';
import BookDetailPage from './pages/BookDetailPage';
import CataloguePage from './pages/CataloguePage';
import CirculationPage from './pages/CirculationPage';
import CopiesPage from './pages/CopiesPage';
import LandingPage from './pages/LandingPage';
import LoginPage from './pages/LoginPage';
import MyLibraryPage from './pages/MyLibraryPage';
import NotFoundPage from './pages/NotFoundPage';
import RangePage from './pages/RangePage';
import SignupPage from './pages/SignupPage';
import StatsPage from './pages/StatsPage';

export default function App() {
  return (
    <BrowserRouter>
      <AuthProvider>
        <Routes>
          <Route path="/" element={<LandingPage />} />
          <Route element={<AuthLayout />}>
            <Route path="/login" element={<LoginPage />} />
            <Route path="/signup" element={<SignupPage />} />
          </Route>
          <Route element={<AppLayout />}>
            <Route path="/catalogue" element={<CataloguePage />} />
            <Route path="/books/:id" element={<BookDetailPage />} />
            <Route path="/range" element={<RangePage />} />
            <Route path="/stats" element={<StatsPage />} />
            <Route
              path="/add"
              element={
                <RequireAuth roles={['admin', 'staff']}>
                  <AddBookPage />
                </RequireAuth>
              }
            />
            <Route
              path="/admin"
              element={
                <RequireAuth roles={['admin', 'staff']}>
                  <AdminPage />
                </RequireAuth>
              }
            />
            <Route
              path="/copies"
              element={
                <RequireAuth roles={['admin', 'staff']}>
                  <CopiesPage />
                </RequireAuth>
              }
            />
            <Route
              path="/circulation"
              element={
                <RequireAuth roles={['admin', 'staff']}>
                  <CirculationPage />
                </RequireAuth>
              }
            />
            <Route
              path="/analytics"
              element={
                <RequireAuth roles={['admin', 'staff']}>
                  <AnalyticsPage />
                </RequireAuth>
              }
            />
            <Route
              path="/my-library"
              element={
                <RequireAuth roles={['admin', 'staff', 'patron']}>
                  <MyLibraryPage />
                </RequireAuth>
              }
            />
            <Route path="*" element={<NotFoundPage />} />
          </Route>
        </Routes>
      </AuthProvider>
    </BrowserRouter>
  );
}
