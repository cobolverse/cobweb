      *> The report card. The lessons page writes grade-file.dat
      *> (one record per lesson) and runs this program to print it.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. TRANSCRIPT.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT GRADE-FILE ASSIGN TO "grade-file.dat"
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD GRADE-FILE.
       01 GRADE-LINE      PIC X(33).
       WORKING-STORAGE SECTION.
       01 GRADE-RECORD.
          05 LESSON-NO    PIC 99.
          05 LESSON-NAME  PIC X(30).
          05 GRADE        PIC X.
             88 IS-DONE   VALUES "A" "B" "C".
       01 END-FLAG        PIC X       VALUE "N".
          88 END-OF-FILE  VALUE "Y".
       01 LESSON-COUNT    PIC 99      VALUE 0.
       01 DONE-COUNT      PIC 99      VALUE 0.
       01 POINTS          PIC 999     VALUE 0.
       01 AVERAGE         PIC 9V99.
       01 AVERAGE-OUT     PIC 9.99.
       01 COUNT-OUT       PIC Z9.
       01 LESSONS-OUT     PIC Z9.
       PROCEDURE DIVISION.
       MAIN-LINE.
           DISPLAY "        COBWEB SCHOOL OF COBOL"
           DISPLAY "          OFFICIAL TRANSCRIPT"
           DISPLAY " "
           DISPLAY "NO  LESSON                          GRADE"
           DISPLAY "--  ------------------------------  -----"
           OPEN INPUT GRADE-FILE
           PERFORM UNTIL END-OF-FILE
               READ GRADE-FILE
                   AT END
                       SET END-OF-FILE TO TRUE
                   NOT AT END
                       MOVE GRADE-LINE TO GRADE-RECORD
                       PERFORM PRINT-LESSON
               END-READ
           END-PERFORM
           CLOSE GRADE-FILE
           DISPLAY " "
           MOVE DONE-COUNT TO COUNT-OUT
           MOVE LESSON-COUNT TO LESSONS-OUT
           DISPLAY "LESSONS PASSED " COUNT-OUT " OF " LESSONS-OUT
           IF DONE-COUNT > 0
               COMPUTE AVERAGE ROUNDED = POINTS / DONE-COUNT
               MOVE AVERAGE TO AVERAGE-OUT
               DISPLAY "GRADE AVERAGE  " AVERAGE-OUT
           END-IF
           IF DONE-COUNT = LESSON-COUNT
               DISPLAY " "
               DISPLAY "*** GRADUATED: COBOL PROGRAMMER ***"
           END-IF
           STOP RUN.
       PRINT-LESSON.
           ADD 1 TO LESSON-COUNT
           IF IS-DONE
               ADD 1 TO DONE-COUNT
           END-IF
           EVALUATE GRADE
               WHEN "A" ADD 4 TO POINTS
               WHEN "B" ADD 3 TO POINTS
               WHEN "C" ADD 2 TO POINTS
           END-EVALUATE
           DISPLAY LESSON-NO "  " LESSON-NAME "    " GRADE.
