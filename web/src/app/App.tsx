import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { lazy, useState } from "react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router";
import { isFinal } from "../api/client";
import { useCourses } from "../api/queries";
import { BarColor } from "../components/BarColor";
import { Loaded } from "../components/Loaded";
import { Safeguard } from "../components/Safeguard";
import { CoursesPage } from "../courses/CoursesPage";
import { NewCoursePage } from "../courses/NewCoursePage";
import { SettingsPage } from "../courses/SettingsPage";
import { LessonPage } from "../lesson/LessonPage";
import { AccountPage } from "../pages/AccountPage";
import { NotionsPage } from "../pages/NotionsPage";
import { Broken } from "./Broken";
import { Frame } from "./Frame";
import { lastCourse } from "./lastCourse";
import { places } from "./places";
import { useUpToDate } from "./upToDate";

// Une seule personne y va : elle n'est chargée que là.
const AdminPage = lazy(() => import("../pages/admin/AdminPage"));

const createClient = () =>
  new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 60_000,
        retry: (failures, error) => failures < 1 && !isFinal(error),
        // Hors ligne, react-query attendrait le réseau sans un mot. On demande quand même, et l'échec se dit.
        networkMode: "always",
      },
      mutations: { networkMode: "always" },
    },
  });

export function App() {
  const [client] = useState(createClient);
  useUpToDate();
  return (
    <Safeguard fallback={<Broken />}>
      <QueryClientProvider client={client}>
        {/* L'adresse et ce qu'elle montre changent d'un coup : en différé, on relirait un parcours qu'on vient de supprimer. */}
        <BrowserRouter useTransitions={false}>
          <Routes>
            <Route path={places.home} element={<Home />} />
            {/* Le chemin et les fiches s'ouvrent à côté de la leçon, qui reste la même : c'est elle qui les montre. */}
            <Route path="/parcours/:course" element={<LessonPage />}>
              <Route index element={null} />
              <Route path="notions" element={null} />
              <Route path="notions/:notion" element={null} />
            </Route>
            <Route element={<Frame />}>
              <Route path={places.courses} element={<CoursesPage />} />
              <Route path={places.newCourse} element={<NewCoursePage />} />
              <Route path="/parcours/:course/reglages" element={<SettingsPage />} />
              <Route path={places.notions} element={<NotionsPage />} />
              <Route path={places.account} element={<AccountPage />} />
              <Route path={places.admin} element={<AdminPage />} />
            </Route>
            <Route path="*" element={<Navigate to={places.home} replace />} />
          </Routes>
        </BrowserRouter>
      </QueryClientProvider>
    </Safeguard>
  );
}

/** Là où l'on en était ; à défaut, ses parcours ; à défaut, de quoi en commencer un. */
function Home() {
  const courses = useCourses();
  return (
    <Loaded query={courses} isAlone waiting={<BarColor of="ground" />}>
      {(all) => {
        const last = lastCourse();
        const place = all.length === 0 ? places.newCourse : last && all.some(({ id }) => id === last) ? places.lesson(last) : places.courses;
        return <Navigate to={place} replace />;
      }}
    </Loaded>
  );
}
